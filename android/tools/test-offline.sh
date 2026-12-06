#!/bin/sh
# Runs the app-logic unit tests (app/src/test) on a plain JVM without Gradle.
# Same inputs as build-apk-offline.sh plus junit 4.13.2 and hamcrest-core 1.3 in TOOLS.
set -e
TOOLS=${TOOLS:-/opt/hwtool}
HERE=$(cd "$(dirname "$0")/.." && pwd)
FRAMEWORK=$(ls "$TOOLS"/android-all-15-*.jar | head -1)   # real org.json implementation
CP="$FRAMEWORK:$TOOLS/junit-4.13.2.jar:$TOOLS/hamcrest-core-1.3.jar"
OUT=$(mktemp -d)
"$TOOLS/kotlinc/bin/kotlinc" -nowarn -jvm-target 1.8 -cp "$CP" -d "$OUT" \
  $(find "$HERE/app/src/main/java" -path '*/core/*.kt') $(find "$HERE/app/src/test/java" -name '*.kt') 2>&1 | grep -v "^Picked up" || true
java -cp "$OUT:$TOOLS/kotlinc/lib/kotlin-stdlib.jar:$CP" org.junit.runner.JUnitCore \
  io.github.taegyu11.hidway.core.RelayControllerTest io.github.taegyu11.hidway.core.SettingsAndEventsTest 2>&1 | grep -v "^Picked up"
rm -rf "$OUT"
