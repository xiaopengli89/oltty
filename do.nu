const PROJECT_ROOT = path self | path dirname
const VT_VERSION = '1.0.2'
const RELEASES = {
    macos: {
        file: 'ghostty-vt-1.0.2.xcframework.zip'
        sha256: '15477209ce86ad1c944f217e925c84acf796ecc51aba7a935aaa1a7769890bd6'
        directory: 'ghostty-vt.xcframework/macos-arm64_x86_64'
    }
    windows_x86_64: {
        file: 'ghostty-vt-1.0.2-x86_64-windows-gnu.zip'
        sha256: 'f16ec4c167631e7feb24b9793d1f4b8e9b922e959c900dee984b111bb94a8fa8'
        directory: 'ghostty-vt-1.0.2-x86_64-windows-gnu'
    }
    windows_arm64: {
        file: 'ghostty-vt-1.0.2-aarch64-windows-gnu.zip'
        sha256: '463f092cd94540580b1e4d3b3e57661b60eceafbf9f74f53ecb2db5eb05cbdd9'
        directory: 'ghostty-vt-1.0.2-aarch64-windows-gnu'
    }
}

def prepare-vt [target: string] {
    let platform = match $target {
        'aarch64-apple-darwin' | 'x86_64-apple-darwin' => 'macos'
        'x86_64-pc-windows-msvc' | 'x86_64-pc-windows-gnu' => 'windows_x86_64'
        'aarch64-pc-windows-msvc' | 'aarch64-pc-windows-gnullvm' => 'windows_arm64'
        _ => { error make {msg: $'Unsupported target: ($target); Linux is not supported'} }
    }
    let release = $RELEASES | get $platform
    let root = $PROJECT_ROOT | path join 'target/ghostty' $VT_VERSION $platform
    let package = $root | path join $release.directory
    let windows = $platform != 'macos'
    let required = if $windows { ['lib/ghostty-vt.lib' 'bin/ghostty-vt.dll' 'bin/ghostty-vt.pdb'] } else { ['libghostty-vt.a'] }
    if not ($required | all {|file| $package | path join $file | path exists }) {
        mkdir $root
        let zip = $root | path join $release.file
        if not ($zip | path exists) {
            print $'Downloading ($release.file)'
            http get --raw $'https://release.files.ghostty.org/libghostty-vt/($VT_VERSION)/($release.file)' | save --raw --force $zip
        }
        if (open --raw $zip | hash sha256) != $release.sha256 {
            rm --force $zip
            error make {msg: 'Release SHA-256 mismatch; retry the download'}
        }
        try { ^tar -xf $zip -C $root } catch {|err|
            if ($package | path exists) { rm --recursive --force $package }
            error make $err
        }
        if not ($required | all {|file| $package | path join $file | path exists }) {
            error make {msg: 'Unexpected release package layout'}
        }
    }
    {package: $package, windows: $windows}
}

# Uses Cargo's default target/<Rust target>/<profile> output layout.
export def build [--profile: string = 'dev', --target: string] {
    let target = $target | default {
        let suffix = match $nu.os-info.name {
            'macos' => 'apple-darwin'
            'windows' => 'pc-windows-msvc'
            _ => { error make {msg: $'Unsupported host: ($nu.os-info.name)'} }
        }
        $'($nu.os-info.arch)-($suffix)'
    }
    let vt = prepare-vt $target
    let target_dir = $PROJECT_ROOT | path join 'target'
    do {
        cd $PROJECT_ROOT
        ^cargo build --profile $profile --target $target
    }
    let folder = match $profile { 'dev' | 'test' => 'debug', 'release' | 'bench' => 'release', _ => $profile }
    let output = $target_dir | path join $target $folder
    let dist = $PROJECT_ROOT | path join 'dist'
    mkdir $dist
    if $vt.windows {
        let destination = $dist | path join 'Oltty'
        if ($destination | path exists) { rm --recursive --force $destination }
        mkdir $destination
        cp --force ($output | path join 'oltty.exe') ($destination | path join 'oltty.exe')
        cp --force ($vt.package | path join 'bin/ghostty-vt.dll') ($destination | path join 'ghostty-vt.dll')
        for file in ['ghostty-vt.dll' 'ghostty-vt.pdb'] {
            cp --force ($vt.package | path join 'bin' $file) ($output | path join $file)
        }
    } else {
        let bundle = $dist | path join 'Oltty.app'
        if ($bundle | path exists) { rm --recursive --force $bundle }
        cp --recursive ($PROJECT_ROOT | path join 'Oltty-app-template') $bundle
        mkdir ($bundle | path join 'Contents/MacOS')
        cp --force ($output | path join 'oltty') ($bundle | path join 'Contents/MacOS/oltty')
    }
}

export def "code sign" [] {
    codesign -s - dist/Oltty.app
    codesign -d -v dist/Oltty.app
}
