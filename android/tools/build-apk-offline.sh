#!/bin/sh
# Builds a signed release APK without Gradle or the Android SDK manager.
#
# Used where Google's Maven/SDK servers cannot be reached. Normally build with
# Gradle (see android/README.md). Inputs, all from Maven Central or Ubuntu:
#   TOOLS/android-all-15-*.jar      Android 15 framework (robolectric), compile classpath
#   TOOLS/android-all-13.jar        Android 13 resource table for aapt2 (Ubuntu's aapt2
#                                   cannot read the Android 14+ table format)
#   TOOLS/kotlinc/                  Kotlin compiler
#   TOOLS/aar/{api,provider,aidl,shared}/classes.jar   Shizuku 13.1.5
#   /usr/lib/android-sdk/platforms/android-23/android.jar  (only its AndroidManifest.xml)
#   aapt2, dalvik-exchange (dx), zipalign, apksigner, keytool
set -e
TOOLS=${TOOLS:-/opt/hwtool}
HERE=$(cd "$(dirname "$0")/.." && pwd)
APP=$HERE/app/src/main
OUT=${OUT:-$HERE/build-offline}
PKG=io.github.taegyu11.hidway
VERSION_CODE=1
VERSION_NAME=0.1.0
FRAMEWORK=$(ls "$TOOLS"/android-all-15-*.jar | head -1)
SHIZUKU="$TOOLS/aar/api/classes.jar:$TOOLS/aar/provider/classes.jar:$TOOLS/aar/aidl/classes.jar:$TOOLS/aar/shared/classes.jar"
STDLIB=$TOOLS/kotlinc/lib/kotlin-stdlib.jar

rm -rf "$OUT" && mkdir -p "$OUT"/res "$OUT"/gen "$OUT"/classes "$OUT"/dex "$OUT"/stage

[ -f "$APP/jniLibs/arm64-v8a/libhidway.so" ] || "$HERE/tools/build-core.sh"

# 1. resources and manifest (AGP fills in the package and applicationId).
# The Android 13 table has no "specialUse" name yet: point the attribute at an
# integer resource holding its value (API 34 FOREGROUND_SERVICE_TYPE_SPECIAL_USE).
(cd "$OUT" && unzip -q -o "$TOOLS/android-all-13.jar" resources.arsc &&
  unzip -q -o /usr/lib/android-sdk/platforms/android-23/android.jar AndroidManifest.xml -d fw &&
  cp resources.arsc fw/ && cd fw && zip -q ../framework-res.apk AndroidManifest.xml resources.arsc)
sed -e "s|<manifest |<manifest package=\"$PKG\" |" -e "s|\${applicationId}|$PKG|g" \
    -e 's|foregroundServiceType="specialUse"|foregroundServiceType="@integer/fgs_special_use"|' "$APP/AndroidManifest.xml" > "$OUT/AndroidManifest.xml"
aapt2 compile --dir "$APP/res" -o "$OUT/res/res.zip"
mkdir -p "$OUT/extra/values" && printf '<resources><integer name="fgs_special_use">1073741824</integer></resources>' > "$OUT/extra/values/fgs.xml"
aapt2 compile --dir "$OUT/extra" -o "$OUT/res/extra.zip"
aapt2 link -o "$OUT/base.apk" -I "$OUT/framework-res.apk" --manifest "$OUT/AndroidManifest.xml" \
  --min-sdk-version 30 --target-sdk-version 35 --version-code $VERSION_CODE --version-name $VERSION_NAME \
  -A "$APP/assets" --java "$OUT/gen" --auto-add-overlay "$OUT/res/res.zip" "$OUT/res/extra.zip"

# 2. code
javac -nowarn -source 8 -target 8 -cp "$FRAMEWORK" -d "$OUT/classes" $(find "$OUT/gen" -name '*.java') 2>&1 | grep -v "^warning\|^Picked up\|^Note:" || true
"$TOOLS/kotlinc/bin/kotlinc" -nowarn -jvm-target 1.8 -no-reflect -Xlambdas=class -Xsam-conversions=class \
  -cp "$FRAMEWORK:$SHIZUKU:$OUT/classes" -d "$OUT/classes" $(find "$APP/java" -name '*.kt') 2>&1 | grep -v "^Picked up" || true
[ -f "$OUT/classes/$(echo $PKG | tr . /)/app/MainActivity.class" ] || { echo "kotlin compile failed"; exit 1; }

# 3. dex (app + Kotlin stdlib + Shizuku)
mkdir -p "$OUT/libs"
for j in $(echo "$SHIZUKU" | tr : ' ') "$STDLIB"; do
  n=$(basename "$(dirname "$j")")-$(basename "$j")
  # dx cannot read Java 9 module descriptors; drop them.
  cp "$j" "$OUT/libs/$n" && zip -q -d "$OUT/libs/$n" 'module-info.class' 'META-INF/versions/*' >/dev/null 2>&1 || true
done
dalvik-exchange --dex --min-sdk-version=26 --output="$OUT/dex/classes.dex" "$OUT/classes" "$OUT"/libs/*.jar 2>&1 | grep -v "^Picked up" || true
[ -f "$OUT/dex/classes.dex" ] || { echo "dx failed"; exit 1; }
# dx does not desugar Java 8 lambdas. Android has no LambdaMetafactory, so any
# invoke-custom left in the dex crashes the app at runtime: refuse to package it.
if command -v dexdump >/dev/null && dexdump -d "$OUT/dex/classes.dex" 2>/dev/null | grep -q "invoke-custom"; then
  echo "error: classes.dex still has Java 8 lambdas (invoke-custom); this APK would crash." >&2
  echo "       Build with Gradle (D8 desugars them) instead." >&2
  exit 1
fi

# 4. package: dex + native core (stored, so the installer extracts it executable)
cp "$OUT/base.apk" "$OUT/unsigned.apk"
(cd "$OUT/dex" && zip -q "$OUT/unsigned.apk" classes.dex)
mkdir -p "$OUT/stage/lib/arm64-v8a" && cp "$APP/jniLibs/arm64-v8a/libhidway.so" "$OUT/stage/lib/arm64-v8a/"
(cd "$OUT/stage" && zip -q -0 "$OUT/unsigned.apk" lib/arm64-v8a/libhidway.so)
zipalign -f -p 4 "$OUT/unsigned.apk" "$OUT/aligned.apk"

# 5. sign (test key; replace with your own release key for distribution)
KS=${KEYSTORE:-$HERE/build-offline-key.jks}
[ -f "$KS" ] || keytool -genkeypair -keystore "$KS" -storepass hidway-test -keypass hidway-test -alias hidway \
  -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=HIDway test" >/dev/null 2>&1
apksigner sign --ks "$KS" --ks-pass pass:hidway-test --ks-key-alias hidway --out "$OUT/HIDway-$VERSION_NAME.apk" "$OUT/aligned.apk"
apksigner verify "$OUT/HIDway-$VERSION_NAME.apk"
ls -la "$OUT/HIDway-$VERSION_NAME.apk"
