#!/bin/bash
# Builds the iOS app without a signature. Needs macOS with Xcode, Rust and the
# generated models; make_icon.py needs Pillow.
#
#   bash crates/ios-app/build.sh device|simulator <output folder> [build number]
set -euo pipefail

kind=$1
output=$2
number=${3:-1}
cd "$(dirname "$0")/../.."

export IPHONEOS_DEPLOYMENT_TARGET=16.0
case $kind in
  device)
    sdk=iphoneos platform=iPhoneOS
    target=aarch64-apple-ios triple=arm64-apple-ios$IPHONEOS_DEPLOYMENT_TARGET
    link=-Wl,-no_adhoc_codesign
    ;;
  simulator)
    sdk=iphonesimulator platform=iPhoneSimulator
    # The simulator runs programs of the Mac's own processor.
    if [ "$(uname -m)" = arm64 ]; then
      target=aarch64-apple-ios-sim triple=arm64-apple-ios$IPHONEOS_DEPLOYMENT_TARGET-simulator
    else
      target=x86_64-apple-ios triple=x86_64-apple-ios$IPHONEOS_DEPLOYMENT_TARGET-simulator
    fi
    link=-Wl,-adhoc_codesign
    ;;
  *)
    echo "The first argument must be device or simulator." >&2
    exit 2
    ;;
esac

cargo build --release --locked --target "$target" -p ios-app

app=$output/AirDominion.app
source=crates/ios-app/app
rm -rf "$app"
mkdir -p "$app/assets/models"
xcrun --sdk "$sdk" clang -target "$triple" -fobjc-arc -fmodules -O2 -Wall -Wextra -Wno-unused-parameter -Werror \
  -I "$source" "$source/main.m" "target/$target/release/libios_app.a" \
  -framework UIKit -framework AVFAudio -framework AVFoundation -framework AudioToolbox \
  -framework Metal -framework QuartzCore -framework CoreGraphics -framework Foundation \
  -Wl,-dead_strip "$link" -o "$app/AirDominion"
xcrun --sdk "$sdk" strip -x "$app/AirDominion"

cp assets/models/*.gltf "$app/assets/models/"
# Cars are not part of the game any more; never ship their models.
rm -f "$app"/assets/models/car_*.gltf
cp LICENSE "$app/"

# The catalogue gives the system every icon size; the loose files serve tools
# that read icons straight from the package.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
python3 "$source/make_icon.py" "$work/icons"
icons=$work/Assets.xcassets/AppIcon.appiconset
mkdir -p "$icons"
mv "$work/icons/icon-1024.png" "$icons/"
echo '{"info":{"author":"xcode","version":1}}' > "$work/Assets.xcassets/Contents.json"
echo '{"images":[{"filename":"icon-1024.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}' > "$icons/Contents.json"
xcrun actool "$work/Assets.xcassets" --compile "$app" --platform "$sdk" \
  --minimum-deployment-target "$IPHONEOS_DEPLOYMENT_TARGET" --app-icon AppIcon \
  --target-device iphone --target-device ipad \
  --output-partial-info-plist "$work/icons.plist" --output-format human-readable-text
cp "$work"/icons/*.png "$app/"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
plist=$app/Info.plist
cp "$source/Info.plist" "$plist"
/usr/libexec/PlistBuddy \
  -c "Merge $work/icons.plist" \
  -c "Set :CFBundleShortVersionString $version" \
  -c "Set :CFBundleVersion $number" \
  -c "Add :CFBundleSupportedPlatforms array" \
  -c "Add :CFBundleSupportedPlatforms:0 string $platform" \
  -c "Add :DTPlatformName string $sdk" \
  -c "Add :DTSDKName string $sdk$(xcrun --sdk "$sdk" --show-sdk-version)" "$plist"
plutil -convert binary1 "$plist"
plutil -lint "$plist"
if [ "$kind" = simulator ]; then
  codesign --force --sign - "$app"
fi
echo "built $app"
