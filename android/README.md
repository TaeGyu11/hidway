# HIDway Android 앱

태블릿에 블루투스로 연결한 키보드와 마우스를 PC로 보내는 앱입니다. PC 앱과 같은 Dashboard 디자인을 씁니다.

## 구조

| 위치 | 역할 |
|---|---|
| `app/src/main/assets/ui/` | 화면 (HTML/CSS/JS, PC 앱 `pc/ui`와 같은 디자인 토큰). 라이트/다크, 태블릿 가로(사이드바)·세로·휴대폰(하단 메뉴) 레이아웃 |
| `app/src/main/java/.../core/` | 앱 핵심 로직 (Android 화면 코드 없음): 릴레이 시작/중지, 코어 이벤트 해석, 설정, 로그, 주소 표시 |
| `app/src/main/java/.../app/` | Android 연결부: WebView 화면과 `Bridge`, Shizuku로 코어 실행(`AndroidPlatform`), 포그라운드 서비스(`RelayService`) |
| `../core` | Rust 코어. 앱 안에 `lib/arm64-v8a/libhidway.so`로 들어가고, Shizuku(shell 권한)로 `hidway serve --json --wait`를 실행합니다 |

추가 라이브러리는 Shizuku(`dev.rikka.shizuku:api`, `provider`)만 씁니다.

## 태블릿 준비 (처음 한 번)

1. [Shizuku](https://shizuku.rikka.app/download/)를 설치하고 무선 디버깅으로 시작합니다.
2. HIDway를 열고 배너의 **권한 허용**을 눌러 Shizuku 권한을 줍니다.
3. 블루투스 키보드/마우스를 태블릿에 연결하고 **시작**을 누릅니다.
4. 대시보드의 "PC에서 연결할 주소"를 PC의 HIDway에 입력하고 Connect를 누릅니다.

태블릿을 재부팅하면 Shizuku를 다시 시작해야 합니다 (Android 제한).

## 빌드

Android Studio 또는 Gradle:

```sh
cd android
./gradlew assembleRelease      # app/build/outputs/apk/release/
./gradlew testDebugUnitTest    # 앱 로직 단위 테스트
```

`preBuild` 전에 Rust 코어를 빌드합니다 (Rust와 `rustup target add aarch64-unknown-linux-musl` 필요, `tools/build-core.sh`). Rust가 없으면 미리 빌드한 코어를 `app/src/main/jniLibs/arm64-v8a/libhidway.so`에 넣으면 됩니다.

`tools/test-offline.sh`는 Gradle 없이 앱 로직 테스트만 돌립니다. `tools/build-apk-offline.sh`(dx 빌드)는 Java 8 람다를 변환하지 못해 실행되는 APK를 만들 수 없으므로, 그런 경우 빌드를 멈춥니다. APK는 Gradle로 빌드하세요.

화면만 브라우저에서 보려면 `app/src/main/assets/ui/index.html?mock=connected`를 엽니다 (`waiting`, `stopped`, `nopriv`, `error`, `starting`, `&theme=dark`).
