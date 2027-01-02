#!/bin/bash
# Makes "Ferrobeat VERSION mac.zip" with one app for Apple silicon and Intel. Runs on a Mac, in the repository.
set -e
V=$(sed -n 's/^version = "\(.*\)\.0"$/\1/p' Cargo.toml | head -1); export MACOSX_DEPLOYMENT_TARGET=11.0
rustup target add aarch64-apple-darwin x86_64-apple-darwin
for t in aarch64 x86_64; do cargo build --release --locked --target $t-apple-darwin; done
A=out/Ferrobeat.app/Contents; rm -rf out; mkdir -p $A/MacOS
lipo -create target/{aarch64,x86_64}-apple-darwin/release/ferrobeat -output $A/MacOS/ferrobeat
cat > $A/Info.plist <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Ferrobeat</string>
<key>CFBundleDisplayName</key><string>Ferrobeat</string>
<key>CFBundleIdentifier</key><string>local.ferrobeat.Ferrobeat</string>
<key>CFBundleExecutable</key><string>ferrobeat</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$V</string>
<key>CFBundleVersion</key><string>$V</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.music</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Ferrobeat records from your microphone when you press record or listen to it through the mixer.</string>
</dict></plist>
P
plutil -lint $A/Info.plist
# Signed without a developer account. Apple silicon refuses to run an app without any signature.
codesign --force --sign - out/Ferrobeat.app; codesign --verify --strict --verbose=2 out/Ferrobeat.app
ditto -c -k --keepParent out/Ferrobeat.app "out/ferrobeat-$V-mac.zip"; ls -la out; lipo -info $A/MacOS/ferrobeat; otool -L $A/MacOS/ferrobeat | grep -v "/System\|/usr/lib" || true
