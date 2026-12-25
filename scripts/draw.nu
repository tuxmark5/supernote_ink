#! /usr/bin/env nu

# Runs the example on the tablet connected with adb, for some seconds or with `test`.

const DIR = path self ..

def main [what: string = 'test'] {
    cd $DIR

    let ndk = $env.ANDROID_NDK_HOME? | default '/usr/lib/android-sdk/ndk/28.2.13676358'
    let path = '/data/local/tmp/supernote_ink'

    with-env { ANDROID_NDK_HOME: $ndk } {
        ^cargo ndk --target arm64-v8a --platform 27 build --release --example draw
    }
    ^adb push target/aarch64-linux-android/release/examples/draw $path
    ^adb shell $'chmod 755 ($path) && ($path) ($what); rm ($path)'
}
