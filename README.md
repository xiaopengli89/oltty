# Oltty

基于 **gpui-kit + libghostty-vt + portable-pty** 的终端应用原型。

## 架构

```
shell ⇄ PTY / Windows ConPTY
            │ 输出字节
            ▼
     libghostty-vt（C ABI）
            │ 屏幕、单元格样式、光标、scrollback
            ▼
     GPUI canvas（字符网格）
```

- 不再依赖 gpui-libghostty，不嵌入 NSView、Wayland 子 surface 或 Ghostty 原生渲染器。
- do.nu 的 build 指令准备官方 **libghostty-vt 1.0.2 预编译库**，build.rs 负责平台链接；
  macOS 静态链接，Windows 动态链接，不使用 libloading 或 libghostty-internal。
- portable-pty 管理 shell 和 IO；读取、写入／尺寸更新、进程等待在后台线程进行。
  有界队列限制积压，终端状态及 FFI 句柄仅在 UI 线程访问。
- 特殊按键／Ctrl 组合使用 Ghostty key encoder，并从终端同步键盘模式；
  普通文本与输入法提交通过 GPUI EntityInputHandler 接入。
- 颜色、粗体、斜体、下划线、删除线、组合字符、光标和滚动历史由 GPUI 绘制。
  未聚焦 panel 的光标绘制为透明内部、1px 描边的空心块；聚焦时遵循 VT 返回的光标样式，
  包括空心块样式。光标颜色保持不透明，不改变字符布局或终端状态。
  聚焦的实心块光标覆盖底色后，使用终端默认背景色重绘光标内字符，避免盖住文字；
  重绘保留粗体、斜体及装饰线，并裁剪到光标内，不改变字符其余部分的颜色。
  光标宽度由 VT 的单元格 WIDE 属性决定：普通字符一列，汉字等宽字符两列；
  位于宽字符尾部时回到首列绘制，覆盖整个字形，不把汉字截成半个光标。
  当前逐单元格绘制，不是 Ghostty 的完整高性能渲染器。
- PTY 查询回复通过 write_pty 回调收集，再异步写回 shell。
- 启动时读取 Ghostty 配置中的 font-family／font-size，界面和终端使用同一字体族。
  UI（Tab、panel 标题及提示文字）和终端共用配置字号，不再分别写死 10/11/12px；
  终端当前行高为 ceil(字号 × 1.2)，不是字体度量行高；
  可在 src/terminal.rs 的 grid_line_height 中调整 1.2，所有行距／光标／PTY 尺寸共用该值。
  网格行高按逻辑像素向上取整，列宽对齐物理像素。macOS 按逻辑点处理，
  其他平台按 96 DPI 转换，再由 GPUI 处理窗口缩放。
  配置按 XDG 目录、Windows `%LOCALAPPDATA%\ghostty`、macOS Application Support 目录顺序读取，旧 config 在 config.ghostty 前；
  支持带引号字体名、相对路径／~/ 的 config-file 引用、可选引用和循环保护。
  接入字体、background、背景图片、command 和 macos-option-as-alt，不加载 Ghostty GUI 主题或其他设置；重复字体族取第一个作为主字体，
  command 默认及 shell: 前缀通过当前 shell 执行，direct: 前缀直接启动指定的可执行文件；配置重载仅影响新会话。
  字形回退由 GPUI 处理，未接入 font-feature／font-variation 或独立粗斜体字体配置。
  找不到配置时使用 Menlo／Consolas／monospace，终端缺省 12pt；修改后可通过 Reload Config 重新加载。
  基础前景／panel 背景使用固定暗色主题，窗口背景可通过 background 配置；程序的 OSC 颜色覆盖仍由 VT 引擎处理。

## 背景颜色

从 Ghostty 配置读取窗口背景颜色，例如：

    background = #282c34

- 复用 libghostty-vt 的颜色解析，支持十六进制（如 #282c34、282c34、#abc）、
  X11 颜色名（如 black、DeepSkyBlue）以及 rgb:／rgbi: 写法；支持双引号包裹的值。
- 背景图片绘制在窗口底色上方。panel 背景独立使用其颜色和透明度，具体见下方窗口背景图片说明。
- 后读取的有效值覆盖此前配置，空值恢复 Oltty 原有的窗口暗色底色；
  无效颜色记录日志并保留此前解析的值。未配置时使用默认窗口背景色。
- Reload Config 更新窗口底色，不重启 shell。
  background-opacity 尚未接入。

## 窗口背景图片

从同一份 Ghostty 配置读取：

    background-image = ~/Pictures/wallpaper.png
    background-image-opacity = 0.5
    background-image-fit = cover

- 图片由 GPUI 在窗口根节点的最底层加载和缓存一个实例，覆盖整个窗口坐标区域，
  不在每个 panel 中重复加载、缩放或贴图。窗口尺寸变化时自动重新适配。
- 支持绝对路径、~/ 和相对于声明该设置的配置文件的路径；空值关闭背景图。
- fit 支持 contain（默认）、cover、stretch、none；当前居中、不平铺。
  background-image-position／background-image-repeat 尚未接入。
- 图片透明度默认 1，映射到 GPUI 的 0–1 范围；未接入 background-opacity 的系统窗口透明度，
  因此不实现 Ghostty 中大于 1 的图片透明度与窗口透明度的组合语义。
- 标题栏、Tab 间空白和分屏间隙不再用不透明纯色遮挡背景图。
  不叠加顶部渐隐遮罩。选中和非选中 Tab 的目录名、Kbd 和关闭图标统一叠加薄暗色阴影：
  原文字下方 1px 绘制相同文本，黑色 alpha 0.7；非选中文字由 #737d8c 提亮为 #8993a0。
  不改变前景颜色、字号或布局，不增加背景块；目录阴影与原文字保持相同的居中和省略规则。
  此处为偏移字形阴影，不是模糊滤镜。可通过 TAB_TEXT_SHADOW_OPACITY／TAB_TEXT_SHADOW_OFFSET_Y 调整。
  关闭图标的阴影与按钮内图标使用相同的组件尺寸和居中位置，仅阴影偏移；不改变按钮点击区域或 hover 行为。
  Underline Tab 容器背景透明，直接露出窗口底色／背景图片；无分段外框内描边。
  当前使用 Underline 样式，不绘制选中背景块；选中项底部显示 2px 灰蓝线 #8ca7b4。
  选中文字和关闭图标为柔和浅色 #e8edf0，未选中 Tab 的文字／Kbd／关闭图标为较暗的 #737d8c；
  hover 不改变颜色或显示内容。
  panel 默认背景使用 PANEL_OPACITY（当前 30%），可透过终端区域看到同一张窗口背景图。
  默认底色只在浮岛层绘制一次，终端 Canvas 不重复覆盖；Vim Visual 等程序显式设置的
  ANSI 单元格背景／反色背景保持不透明，不应用 panel 透明度。
  是否绘制背景由 VT 是否返回显式颜色／反色属性决定，不通过 RGB 是否等于默认底色判断；
  Oltty 鼠标选区继续使用独立的选区颜色。
  不对 Tab／panel 整体应用透明度。普通字符、光标、标题文字与描边都不额外降低 alpha；
  仅 shell 指定的 ANSI faint 样式保留终端协议的暗化效果。
  背景比例可在 src/appearance.rs 的透明度常量中调整。
- 缺失文件或图片加载失败时退回配置的 background（未配置时为窗口深色底色），不影响会话；
  配置修改后可通过 Reload Config 重新加载。

## 重新加载配置

- Windows 标题栏左侧显示菜单按钮，使用 gpui-kit 下拉菜单，包含 Reload Config。
- macOS 使用系统菜单栏，在 Oltty 菜单中提供 Reload Config 和 Quit Oltty，不增加窗口内菜单按钮。
- Reload Config 重新读取默认配置文件及 config-file 引用，更新所有 Tab／panel 的字体族、字号，
  以及整个窗口的底色、背景图片、图片透明度和 fit；清理图片缓存，同一路径替换图片也可重新加载。
  字体变化通过现有布局测量同步 VT／PTY 尺寸，保留 shell、输出、cwd、Tab 和分屏状态。
  Windows 下拉菜单关闭后恢复活动终端的输入焦点。
- 只重新加载当前已支持的配置项；theme／palette 等未接入项仍忽略。
  不提供自动监听或配置错误弹窗；读取失败会记录日志并沿用现有解析器的默认／部分配置行为。

## macOS Option 键

支持 Ghostty 配置项 macos-option-as-alt，默认 false：

- false：Option 字符输入继续交给系统，例如 Option+S 输入 ß。
- true：左右 Option 都作为 Alt，字符和重复按键交给 libghostty 键盘编码器。
- left／right：仅指定一侧作为 Alt，另一侧保留系统字符输入。
- 空值恢复 false；无效值记录日志并保留此前解析的值。Windows 忽略这个设置。

读取配置时应用于新会话，Reload Config 同时更新已有会话（包括不可见 Tab），不重启 shell。
libghostty 从终端同步键盘模式会重置此选项，因此每次编码前重新设置它；
Alt 字符使用不含 Option 转换、保留 Shift 的文本，不发送系统转换后的 ß 等字符。
编码仍遵循终端当前的 Alt／Kitty 等模式，不手工拼接 ESC。
输入法预编辑、Command／工作区快捷键的优先级不变。
GPUI 事件不提供左右修饰键信息，左右 Option 通过 macOS 当前会话键状态区分；
这不是事件自带的侧别信息，快速排队／合成事件的侧别仍需实机核对。

## 界面与会话

- 窗口底色 #0e1014，panel 使用 #191d24 的半透明表面，Tab 背景透明；
  标题栏、红黄绿区域及 Tab 间空白均属于窗口背景，不叠加顶部渐隐遮罩，没有硬分界或分隔线。
  panel 为浮岛：12px 圆角、1px 清晰边线及轻量阴影，聚焦边线略亮；
  侧边／底部及分屏间距为 10px；Tab 常规字号下上下各留 4px，
  内容容器不再额外叠加顶部间距，不显示底部信息栏。
- gpui-kit 内置 TitleBar 显示 Underline 样式 TabBar／Tab 和右侧新建标签的 circle-fading-plus 图标按钮，无 Oltty 可见标题或其他操作工具栏。
  circle-fading-plus 来自 gpui-kit 完整图标库，通过 icon_assets 单独补充到默认组件资源，不打包完整图标库。
  图标大小为 16px，可在 src/appearance.rs 的 NEW_TAB_ICON_SIZE 调整，不改变按钮点击区域。
  macOS 保留系统红黄绿按钮及顶部拖动区域。
- 顶部高度按配置字号适配（常规字号下为 34px），Tab 与交通灯按同一中心线布局；
  Underline 标签使用 XSmall／Small 尺寸（常规高度 26px），匹配组件的下划线布局，不改变字号。
  Underline 不使用分段圆角选中块；panel 圆角和现有主题圆角配置保持不变。
  快捷键提示悬浮在 Tab 左侧，关闭按钮悬浮在右侧，均不参与正常布局；目录名相对整个 Tab 居中。
  目录区域两侧按 Kbd 的实际字体测量宽度及关闭按钮宽度，对称预留控件空间和 8px 间距，
  不再按字号倍数留出过大空白；目录最小宽度 64px、最大宽度 128px，避免文字与浮动控件重叠。
  短目录保留最小宽度并居中，长目录沿用 GPUI text_ellipsis 的单行省略，不手动截断路径；
  完整 cwd 仍保留在无障碍名称中。以上间距和宽度可在 src/appearance.rs 的 TAB_DIRECTORY_* 调整。
  Tab 使用自适应、整组居中的宽度逻辑，不再始终 filling space：
  标签少时每项采用 260px 的舒适宽度（TAB_PREFERRED_WIDTH），整组收拢居中；
  标签增多时扣除组件间距后均分可用区域，逐步收窄到目录最小宽度加两侧控件预留空间。
  达到最小宽度后不再压缩，整组最大不超过现有容器上限，超出部分横向滚动；
  目录最小宽度仍保留当前配置值，字号、目录居中、省略及悬浮控件不变，不推动独立的新建按钮。
  新建按钮是 Tab 容器之外的独立控件，右边缘与 panel 右边缘对齐，共用 PANEL_GAP（10px）外侧留白。
  Tab 左侧留 20px 拖动空白，Tab 与新建按钮之间留 20px 拖动间隙，按钮右侧不再另加拖动占位。
  按钮固定在滚动区域外，点击使用与 ⌘T 相同的 cwd 继承和聚焦逻辑。
  按钮透明且没有 hover 底色变化；空白区域由 TitleBar 处理窗口拖动，不用于触发新建或滚动。
  Tab 本身只负责切换，不使用距离阈值判断窗口拖动；拖动窗口使用左右空白区域。
  拖动留白和按钮间距在 src/appearance.rs 的 TITLE_BAR_DRAG_GAP／NEW_TAB_BUTTON_GAP 调整。
  目录区域仍保留自己的最小／最大宽度、居中和省略逻辑。
  背景仍透明，Kbd 在左侧、关闭按钮在右侧；内容的最小宽度无法容纳时保留横向滚动。
  标签超出时使用组件的 ScrollHandle 横向滚动；tab 区域在 capture 阶段统一处理
  触控板像素事件和鼠标滚轮行事件，将水平或垂直的主方向输入映射到横向偏移并限制边界。
  处理后阻止同一事件再次被内置滚动处理，不改变焦点；遮挡 tab 的菜单不穿透滚动。
  标题栏中的 tab 容器另有基于窗口 viewport 的宽度上限，不依赖内容撑开的宽度。
  新建／鼠标选择／快捷键切换时仍将选中标签滚入可见区域，使用内置滑动下划线指示器。
  关闭按钮无底色且始终显示，不显示遮挡内容的 Tooltip。
  标签左侧使用 gpui-kit Kbd 显示实际快捷键，例如 ⌘1，后面显示聚焦 panel 的 cwd 最后一级目录；
  Kbd 从已注册的 SelectNumberedTab 快捷键读取，背景透明，字体族／字号与终端和目录名一致；
  Kbd、目录名和关闭图标使用同一选中／未选中文字颜色，随 Tab 选中状态同步变化。
  编号按当前排列顺序生成，关闭标签后连续更新，不使用内部 Tab／pane ID。
  无障碍名称保留编号和完整路径；不显示 shell 名称和面板计数。panel 的右下角仍显示完整 cwd。
  ⌘1～⌘9 切换到对应编号标签，并聚焦该标签的活动 panel、滚动显示选中标签；
  不存在的编号不执行操作。没有绑定切换快捷键的标签（当前为第 10 个及以后）不显示左侧编号或 Kbd，
  使用鼠标或循环快捷键切换；⌘9 对应第 9 个而非最后一个。
  标题显示时把当前用户的 home 目录缩写为 ~：home 本身的 Tab 显示 ~，
  子目录 Tab 仍显示最后一级目录，panel 标题显示 ~/子路径（Windows 使用 ~\子路径）。
  home 从 HOME／USERPROFILE 读取，按完整路径组件匹配，不误替换名称相似的目录；
  仅修改显示，不改变会话 cwd 或 Tab 的完整路径无障碍名称。
- 浮岛边缘留 4px 圆角保护，终端再留 6px 字符网格内边距；
  网格测量、PTY 尺寸与输入法定位共用其内容区域。
- 每个标签保存独立焦点和嵌套左右／上下分屏。新分屏初始等比例，间隔 10px。
  使用 gpui-kit 的 h_resizable／v_resizable 和 resizable_panel，拖动间隙可调整两侧尺寸；
  容器、命中区域、resize 光标、拖拽和最小尺寸限制由组件处理。
  不显示常驻分割线，只绘制手柄的动画块：hover 20px、按下 28px、拖动 44px，厚度 3px，
  使用组件主题的 motion 时长／曲线及渐变透明度，离开后缩小淡出。
  10px 间隙由相邻容器各留 5px，手柄位于间隙中央；panel 圆角／边框不变。
  每处分屏有稳定 ID 和独立 ResizableState，切换 Tab／焦点或新增子分屏不会重置已有尺寸；
  关闭／折叠分屏时清理对应状态。不跨应用重启保存尺寸。
  panel 尺寸变化仍通过现有 canvas 测量同步 VT 网格与 PTY。
- panel 右侧使用 gpui-kit 内置覆盖式纵向 Scrollbar，不把终端放进外层滚动容器。
  上下端点跟随字符网格边界，不额外增加 inset；右侧距 panel 内边界保留较小的 4px 留白，
  普通／悬停／拖动状态一致，滑块保留圆角。可通过 PANEL_SCROLLBAR_RIGHT_INSET／
  PANEL_SCROLLBAR_RADIUS 调整右侧间距与圆角；保留终端容器裁剪，不改变字符网格内边距。
  有历史内容时悬停滚动条区域可显示，支持拖动滑块和点击轨道跳转；没有历史时不显示。
  滑块尺寸／位置取自 libghostty 的 total／offset／len 行数据，并按终端行高映射到像素。
  滚轮、新输出、输入回到底部及 panel 尺寸变化同步更新滚动条；每个 panel 独立保存视口。
  滚动条交互通过 VT 的绝对行滚动接口改变历史视口，不调整 shell 光标或 PTY 尺寸。
  保留组件的 hover／拖动及动画行为，不增加常驻占位宽度，不改变字体、行高或网格布局。
- panel 标题在右下角显示自身 cwd，使用与终端一致的字体和字号，无原生文字叠层。
  cwd 从 VT PWD 数据读取，跟随 shell 的 OSC 7／9／1337 上报更新，解码 file URI 及百分号转义；
  如果 shell 不上报 cwd，则保持会话启动目录，不通过解析提示符猜测路径。
- 切换标签仅移除不可见的 GPUI 元素，后台会话继续接收和解析输出。
- 面板尺寸变化同步 VT 网格与 PTY 尺寸；点击面板切换焦点。
  点击窗口边距或未被控件处理的空白区域时，保持当前聚焦 panel 的终端输入焦点，
  不把键盘／IME 输入焦点交给窗口背景容器；已由子控件处理的点击不强制抢回焦点。
- shell 在首次有效的 panel 内容布局后才启动，不使用固定毫秒延时。
  canvas prepaint 测量字体列宽与实际内容区域，先调整空白 VT，再以相同尺寸创建 PTY 并启动 shell；
  不让首个 prompt 按默认 80×24 生成。启动回调在当前布局／effect 周期结束后读取最新有效尺寸，
  跳过零尺寸、非有限值及不足一个字符单元的区域，每个 panel 只启动一次。
  启动失败显示在对应 panel 中，不因重绘反复启动；关闭 panel 后不再启动待处理会话。
- 终端焦点上下文单独绑定 Tab／Shift+Tab，经 Ghostty key encoder 写入 PTY，
  不再触发 UI 的默认焦点遍历；Ctrl+Tab／Ctrl+Shift+Tab 仍切换标签。
- macOS 普通可打印字符的长按重复事件直接提交到终端，避免进入系统的长按重音选择路径；
  首次按键和输入法预编辑仍使用原生输入流程，消费重复事件以避免双重提交。
  特殊键／Ctrl 组合沿用 VT 按键编码器的重复事件；重复延迟和频率由系统决定，不添加计时器。
  macos-option-as-alt 启用的一侧例外，其首次及重复按键统一使用 VT 编码器。
- 终端支持左键拖拽线性选择、跨行选择及反向选择，松开鼠标后保留选区；
  双击选中单词，三击选中一行；继续按住拖动时分别按单词／行扩展选区。
  点击次数使用 GPUI 的平台事件，词／行边界及软换行处理交给 libghostty 原生选区手势，
  不自行分词或维护双击计时器，选区颜色及复制方式保持不变。
  点击重新开始选择，输入／粘贴时清除选区。拖出 panel 仍更新至网格边缘，窗口内释放结束拖拽。
  可在拖拽时滚轮滚动历史并扩展选择，尚无越界定时自动滚动或矩形选择。
  选区端点由 libghostty 的原生手势状态跟踪，GPUI 根据 VT 返回的逐行范围绘制不透明高亮及深色文字；
  复制使用 VT 原生纯文本格式化，处理软换行与字素，不拼接可见网格字符，也不复制 ANSI 转义。
  只在用户按复制快捷键时写系统剪贴板，无选区时不改剪贴板；Ctrl+C 仍发送给 shell。
- shell 默认使用 SHELL；Unix 缺省 /bin/sh，Windows 缺省 COMSPEC／cmd.exe。
  macOS 在创建 UI／PTY 线程前初始化 locale：LANG 缺失或为空时，从系统语言和地区
  使用 objc2／Foundation 的 NSLocale 补齐如 zh_CN.UTF-8 的 LANG；读取失败则补齐
  en_US.UTF-8。随后调用 setlocale(LC_ALL, "")，失败时回退到 en_US.UTF-8 并更新 LANG；
  PTY 子进程继承此环境。不设置 LANGUAGE，不维护首选语言列表或名称转换逻辑。
  不强制覆盖有效的用户 locale，不修改 LC_ALL／LC_CTYPE／LESSCHARSET；显式有效的
  非 UTF-8 locale 仍需用户自行调整。Windows 编码环境保持不变，终端数据流仍使用 UTF-8。
  首个会话默认使用用户 home（优先 HOME，其次 USERPROFILE，需为有效的绝对目录），
  避免双击 .app 时进入进程的 / 工作目录；命令行启动也使用同样的 home 默认值。
  未找到有效 home 时回退到应用启动工作目录。新建 Tab 和左右／上下 split 继承当前聚焦 panel 的最新 cwd。
  在创建前读取 VT 的真实 cwd，不使用缩写为 ~ 的标题或末级目录作为进程路径；
  缺少有效的绝对 cwd 时回退到首个会话的默认目录。跟随 shell 的 OSC cwd 上报，
  不上报时只能继承该会话最后已知的目录，不查询 shell 进程或解析提示符。
- shell 退出后保留输出，显示退出提示；手动关闭面板。
- 关闭面板、标签或退出会关闭对应 IO 并请求终止 shell，在后台等待回收。
  **没有运行中任务的关闭确认，也不保证清理全部后代进程**，请先保存工作。

## 预编译库与平台链接

固定使用 **libghostty-vt 1.0.2**，均下载官方预编译包，不依赖 Zig 或 Git：

- macOS arm64／x86_64：使用官方 XCFramework 的
  macos-arm64_x86_64/libghostty-vt.a（universal archive），静态链接。
  不误用 iOS slice，不生成或部署 dylib，不设置 VT 的 rpath。
  运行／分发时无需额外携带 libghostty-vt 动态库。
- Windows x86_64／arm64：下载对应的 windows-gnu ZIP，
  通过 lib/ghostty-vt.lib 导入库动态链接，支持 MSVC。
  构建成功后将 ghostty-vt.dll 和 ghostty-vt.pdb 复制到 target 中的 exe 旁边；
  分发时必须携带 DLL，不使用包内的 ghostty-vt-static.lib。
- 不支持 Linux。各平台的 Rust／GPUI 编译、链接与运行仍需实机验证。
  参考 [官方安装说明](https://lib.ghostty.org/vt/installing.html#installing-releases)。

do.nu 内固定发布文件名和官方 SHA256SUMS 校验值，下载校验成功后才解压。
下载后直接解压到 target/ghostty/1.0.2/<平台>，使用包内原有的目录结构。
所需库文件已存在就跳过下载和解压；不维护指纹、缓存元数据或构建锁。
不同 Cargo profile 共用同一份库；需要重新下载时删除对应平台目录即可。
完全移除源码／依赖 tarball 下载、本地 VT 构建和 macOS dylib 部署，不提供源码构建回退。

do.nu build 用 $nu.os-info 的 name／arch 推导 host；未传 --target 时使用 host，
不调用 rustc 查询，也不读取 CARGO_BUILD_TARGET。按选定 target 下载对应库，
然后执行 cargo build --profile <profile> --target <target>，保证库与编译目标一致。
采用 Cargo 默认的项目 target/<Rust target>/<profile> 输出布局，不使用 Cargo JSON 产物解析。
dev／test 的目录为 debug，release／bench 的目录为 release，自定义 profile 使用自身名称；
Cargo 成功后生成 dist 分发目录：
- macOS：将项目根目录的 Oltty-app-template 模板复制为 dist/Oltty.app，
  再将二进制放入 Contents/MacOS/oltty；重新构建会替换这份生成的 bundle。
  模板 Bundle ID 为 com.oltty.app，不修改原始模板内容，也不携带额外 VT 动态库。
- Windows：重建 dist/Oltty，仅复制 oltty.exe 和 ghostty-vt.dll，不包含 PDB；
  同时保留原 target 输出目录里的 DLL／PDB，方便直接运行编译产物。
dist 用于用户发布，不复制 PDB／dSYM 符号文件；Windows 重建发布目录以避免旧 PDB 遗留。
不提供签名或公证工作流。不再强制 --target-dir；
分发步骤依赖 Cargo 默认输出目录，自定义输出目录需要自行调整脚本。

脚本不提供 offline 参数，也不处理 Cargo 的离线环境设置；cargo clean 会删除缓存。
此简化脚本不处理同时下载／解压同一平台包的并发构建，首次准备时请只运行一个指令。

src/vt.rs 保留按 1.0.2 官方头文件核对的 ABI；只改变平台链接方式，不引入 libloading。
终端初始化校验库版本为 1.0.2。升级版本需同时复核 FFI 和下载校验值。
库目录固定为项目 target/ghostty/1.0.2 下对应平台包的路径，build.rs 根据 Cargo TARGET 选择，
不提供库路径环境变量覆盖。VS Code／rust-analyzer 直接运行 Cargo 也使用同一路径。
build.rs 仅校验并输出平台链接指令，不下载源码或调用外部命令。
裸 cargo build 不自动准备／部署库，建议使用 do.nu build；首次使用或 cargo clean 后需要先准备库。
界面、PTY 和 VT 库均为必需功能，不提供 Cargo feature 开关。

## 手动运行（本次未执行）

需要 Rust 1.95+、Nushell、tar（macOS／现代 Windows 自带），以及 gpui-kit 的系统开发环境。
两端均不需要 Zig 或 Git；仍需 Rust／GPUI 对应平台的 SDK、链接器和开发环境。
在项目目录中使用 Nushell：

```nu
source do.nu
build
build --profile release
# 可选目标：
build --profile release --target aarch64-apple-darwin
# 构建后直接运行产物，不再次触发 Cargo：
./target/aarch64-apple-darwin/release/oltty
```

以上运行路径以默认 target-dir 下的 macOS arm64 为例；其他平台替换 target triple。
可直接打开 dist/Oltty.app，或运行 dist/Oltty/oltty.exe。
Windows 分发时需保留 exe 旁的 ghostty-vt.dll；macOS 不需要额外的 VT 动态库。

macOS 若系统头文件查找有问题，可以在运行前设置：

```nu
$env.SDKROOT = (^xcrun --sdk macosx --show-sdk-path | str trim)
```

## 快捷键

| 操作 | macOS | Windows／Linux |
| --- | --- | --- |
| 新标签 | ⌘T | Ctrl+Shift+T |
| 关闭面板 | ⌘W | Ctrl+Shift+W |
| 关闭标签及所有面板 | ⇧⌘W | Ctrl+Shift+Alt+W |
| 左右分屏 | ⌘D | Ctrl+Shift+D |
| 上下分屏 | ⇧⌘D | Ctrl+Shift+Alt+D |
| 下一个／上一个标签 | Ctrl+Tab / Ctrl+Shift+Tab | 同左 |
| 按编号切换标签 1～9 | ⌘1～⌘9 | — |
| 循环切换面板 | ⌘⌥→ | Ctrl+Alt+→ |
| 粘贴 | ⌘V | Ctrl+Shift+V |
| 复制选区 | ⌘C | Ctrl+Shift+C |
| 退出 | ⌘Q | Ctrl+Shift+Q |

粘贴使用 VT 引擎的 bracketed-paste 模式与编码器；没有确认弹窗时，
拒绝未启用 bracketed paste 的多行内容，以及可伪造粘贴结束的内容。
不自动授权程序读取／写入系统剪贴板。

## 代码和验证

- src/workspace.rs：不依赖 GUI 的标签状态与二叉分屏树。
- src/config.rs：Ghostty 字体、背景图片及 macOS Option 键配置读取；不修改用户配置文件。
- src/app.rs：窗口、Underline 标签、布局和 GPUI 悬浮标题。
- src/appearance.rs：窗口／Tab／panel 独立底色与分屏间距。
- src/assets.rs：默认组件资源与单独补充的 CircleFadingPlus／Menu 图标。
- src/split_handle.rs：内置 resize 手柄的无线外观，保留 hover／按下／拖动动画块。
- 终端字符统一使用 VT 返回的字素内容，通过 GPUI shape_line／paint 绘制；
  │、─、┌、┼ 等表格字符也使用字体字形，不替换为几何线段。
- do.nu：准备／缓存 1.0.2 预编译库，调用 Cargo，仅在 Windows 部署 DLL／PDB。
- build.rs：校验链接库，macOS 静态链接／Windows 动态链接。
- src/vt.rs：C FFI、句柄生命周期、VT 快照、原生选择／复制和按键／粘贴编码。
- src/terminal.rs：PTY、后台 IO、GPUI 绘制、鼠标选择、焦点和基础输入法接线。

按 AGENTS.md 的“不构建项目”约束，本次仅核对官方头文件、ZIP 校验值与布局、
Nu 解压／缓存／文件部署流程，以及语法／格式检查；
**没有执行构建指令，没有 cargo build/check/test/clippy、Zig build 或应用启动。**
这些检查不验证 Rust 编译、最终平台链接或运行时行为。项目自身的单元测试已移除。

格式检查不构建项目：

    cargo fmt --all -- --check

## 当前边界

这是迁移后的基础实现，不是功能完整的终端：

- 未实现鼠标应用协议、选区越界自动滚动／矩形选择、搜索、完整 Kitty 键盘事件（含释放）、
  Kitty 图片、超链接交互、铃声／通知，以及所有终端 effects。
- 输入法仅接通基础预编辑、提交和候选窗定位，尚未实机验证；复杂文本、宽字符、
  字体回退、光标闪烁和高吞吐性能还需完善与验证；焦点空心光标尚需实机核对。
- 没有标签重命名／拖动或会话恢复，分屏尺寸不跨重启保存；cwd 跟随依赖 shell 上报。
- Windows ConPTY 生命周期、DPI、动态库加载，以及各平台 GPUI 窗口／输入交互均需实机验证。
