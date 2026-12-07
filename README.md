# HIDway

**Android 태블릿(폰)에 블루투스로 연결한 키보드와 마우스를, 네트워크 너머의 Windows PC에 "직접 꽂은 USB 키보드·마우스"로 넘겨 주는 프로그램입니다.**

VirtualHere 같은 USB 공유 프로그램은 실제 USB 장치만 넘길 수 있고, 블루투스로 연결된 장치는 다루지 못합니다. HIDway는 태블릿이 블루투스 입력을 받아 **가상 USB HID 장치**를 만들고, 이를 표준 USB/IP 프로토콜로 PC에 연결합니다. 그래서 PC에서는 드라이버, 게임, 원격 프로그램 모두 평범한 USB 키보드·마우스로 인식합니다.

```
블루투스 키보드·마우스
        │ (Bluetooth)
        ▼
Android 태블릿 ── HIDway 앱 ── 입력 읽기 → USB HID 리포트 → USB/IP 서버 (TCP 3240)
        │ (같은 Wi-Fi 또는 Tailscale)
        ▼
Windows PC ── usbip-win2 (가상 USB 컨트롤러) ── HIDway PC 앱 ── "HID 키보드 장치", "HID 규격 마우스"
```

![PC 앱 대시보드](docs/images/pc-dashboard.png)

## 이런 때 쓰면 좋아요

- 집 밖에서 태블릿으로 집 PC에 **원격 스트리밍**(Moonlight, Parsec, Chrome 원격 데스크톱 등)으로 접속하면서, 태블릿에 연결한 키보드·마우스를 PC에 **USB 장치처럼** 쓰고 싶을 때
- 원격 프로그램의 입력 방식으로는 안 되는 게임, 단축키, 한/영 키를 그대로 쓰고 싶을 때
- 블루투스 키보드·마우스 하나로 태블릿 옆의 PC를 함께 쓰고 싶을 때

## 주요 기능

| 기능 | 설명 |
| --- | --- |
| 진짜 USB 장치로 인식 | PC에는 부트 프로토콜 키보드와 16비트 마우스(휠, 가로 스크롤 포함)가 합쳐진 USB 복합 장치로 보입니다 |
| 다른 앱 입력 차단 | 릴레이가 켜져 있으면 키보드·마우스를 태블릿에서 독점합니다. 입력은 PC로만 가고, 스트리밍 앱 등 태블릿의 다른 앱은 받지 않습니다. 새로 연결된 장치도 즉시 독점합니다 |
| 마우스 감도 맞추기 | PC 마우스 DPI ÷ 블루투스 마우스 DPI × 미세 조정 배율로, PC에서 쓰던 마우스와 같은 감도로 맞춥니다 |
| 한/영, 한자 키 | 한/영 → LANG1, 한자 → LANG2로 보내 Windows 한국어 입력기에서 그대로 동작합니다 |
| Caps/Num Lock 표시 | PC의 키보드 LED 상태를 태블릿 앱에 보여 줍니다 |
| 자동 재연결 | 네트워크가 잠깐 끊기거나 태블릿 앱이 다시 시작되면 PC 앱이 자동으로 다시 연결합니다 |
| 장치 자동 감지 | 블루투스 장치를 릴레이 시작 후에 연결해도 자동으로 잡습니다 |
| 상태 대시보드 | 연결, 드라이버, 지연 시간, Shizuku 권한, Tailscale 상태를 한 화면에서 봅니다 (라이트/다크) |
| 로그 | 오류와 경고를 기록하고, 줄을 더블클릭(모바일은 두 번 탭)하면 바로 복사합니다 |
| 시스템 트레이 | PC 앱은 창을 닫아도 트레이에서 계속 동작합니다 |

## 필요한 것

### 태블릿 (또는 폰)

| 항목 | 내용 |
| --- | --- |
| Android | **11 이상**, **arm64** (64비트 ARM). 루팅 필요 없음 |
| [Shizuku](https://shizuku.rikka.app/download/) | 필수. 앱이 입력 장치(`/dev/input`)를 읽고 독점하려면 셸 권한이 필요하며, Shizuku가 이 권한을 줍니다. 무선 디버깅으로 실행합니다 |
| 블루투스 키보드·마우스 | 태블릿에 블루투스로 연결된 장치. 키보드만, 마우스만 써도 됩니다 |
| 네트워크 | PC와 같은 Wi-Fi, 또는 [Tailscale](https://tailscale.com/download) |

테스트한 기기: Lenovo Legion Y700 (4세대), Android 16.

### Windows PC

| 항목 | 내용 |
| --- | --- |
| Windows | **10 / 11, 64비트** |
| [usbip-win2](https://github.com/vadimgrn/usbip-win2/releases) | 필수. 네트워크로 받은 USB 장치를 Windows에 붙여 주는 가상 USB 드라이버입니다. **한 번만** 설치하세요 (중복 설치 시 아래 문제 해결 참고) |
| Microsoft Edge WebView2 런타임 | PC 앱 화면에 필요합니다. Windows 11과 최신 Windows 10에는 이미 들어 있습니다. 없으면 [Microsoft 다운로드](https://developer.microsoft.com/microsoft-edge/webview2/)에서 "Evergreen Bootstrapper"를 설치하세요 |
| [Tailscale](https://tailscale.com/download) | 선택. 집 밖에서 쓸 때 필요합니다. 태블릿과 PC에 모두 설치하고 같은 계정으로 로그인합니다 |

## 다운로드

[Releases](https://github.com/TaeGyu11/hidway/releases) 페이지에서 받습니다.

| 파일 | 설치할 곳 |
| --- | --- |
| `HIDway-0.1.0-windows-x64.exe` | Windows PC. 설치 없이 실행하는 단일 파일입니다 |
| `HIDway-0.1.0-android-arm64.apk` | 태블릿. 파일을 열어 설치합니다 ("출처를 알 수 없는 앱" 허용 필요) |

PC 앱은 코드 서명이 되어 있지 않아 처음 실행할 때 Windows SmartScreen 경고가 나올 수 있습니다. "추가 정보" → "실행"을 누르세요.

## 처음 설정하기

### 1. PC: usbip-win2 설치

1. [usbip-win2 릴리스](https://github.com/vadimgrn/usbip-win2/releases)에서 최신 설치 파일(`USBip-x.x.x.x-x64.exe`)을 받아 설치합니다.
2. 설치 안내에 테스트 서명 모드가 필요하다고 나오면 그대로 따르고 재부팅합니다.
3. HIDway PC 앱을 실행해 **가상 HID 드라이버**가 "정상"으로 나오는지 확인합니다.

### 2. 태블릿: Shizuku 준비 (처음 한 번)

1. **개발자 옵션 켜기**: 설정 → 태블릿 정보 → **빌드 번호**를 7번 누릅니다.
2. 태블릿을 **Wi-Fi에 연결**합니다 (무선 디버깅은 Wi-Fi가 있어야 켜집니다).
3. Shizuku를 열고 "무선 디버깅으로 시작"의 **페어링**을 누릅니다. 알림 권한을 허용합니다.
4. 설정 → 시스템 → 개발자 옵션 → **무선 디버깅**을 켜고, **페어링 코드로 기기 페어링**을 누릅니다.
5. 알림창의 Shizuku 알림에 **6자리 코드**를 입력합니다. "페어링 성공"이 뜨면 끝입니다.
6. Shizuku에서 **시작**을 누릅니다. "Shizuku 실행 중"이 나오면 성공입니다.

태블릿을 **재부팅할 때마다** 무선 디버깅을 켜고 Shizuku에서 "시작"을 다시 눌러야 합니다 (Android 제한). 페어링은 다시 할 필요가 없습니다.

Tailscale(VPN)이 켜져 있을 때 페어링이나 시작이 안 되면, 잠깐 Tailscale을 끄고 다시 해 보세요. Shizuku가 실행된 뒤에는 다시 켜도 됩니다.

### 3. 태블릿: HIDway 앱

1. APK를 설치하고 HIDway를 엽니다.
2. 배너의 **권한 허용**을 눌러 Shizuku 권한을 줍니다.
3. 블루투스 키보드·마우스를 태블릿에 연결합니다.
4. **시작**을 누릅니다. 알림이 생기고, 화면을 꺼도 계속 동작합니다 (알림에서 바로 중지할 수 있습니다).
5. 대시보드의 **PC에서 연결할 주소**를 확인합니다 (Wi-Fi 주소, Tailscale 주소).

![태블릿 앱 대시보드](docs/images/tablet-dashboard.png)

### 4. PC: 연결

1. HIDway PC 앱의 **태블릿 IP**에 태블릿에 나온 주소를 넣습니다. 집 밖이면 Tailscale 주소(`100.x.x.x`)를 씁니다. 포트는 기본 `3240`.
2. **Connect**를 누릅니다.
3. 배너가 "연결됨"이 되고, 장치 관리자에 "HID 키보드 장치"와 "HID 규격 마우스"가 생기면 성공입니다.

창을 닫아도 트레이에서 연결이 유지됩니다. 완전히 끄려면 트레이 아이콘 메뉴에서 "종료"를 누르세요.

## 원격 스트리밍과 함께 쓰기

1. 태블릿 HIDway 설정에서 **장치 독점 사용**을 켜 둡니다 (기본값).
2. HIDway에서 **시작**을 누르고 PC 앱에서 **Connect**합니다.
3. 원격 스트리밍 앱(Moonlight, Parsec 등)을 열어 PC 화면을 봅니다.
4. 키보드·마우스 입력은 USB/IP로만 PC에 들어가고, 스트리밍 앱은 이 입력을 받지 않습니다. 태블릿 대시보드의 **다른 앱 입력 차단**이 "차단 중"이면 정상입니다.

스트리밍 앱의 화면 터치 입력은 그대로 동작합니다. 키보드·마우스 입력이 두 번 들어가면 "다른 앱 입력 차단" 상태와 로그를 확인하세요.

## 마우스 감도 맞추기

태블릿 앱 → 설정 → **마우스 감도 맞추기**

- **PC 마우스 DPI**: PC에서 평소 쓰던 마우스의 DPI (예: 1600)
- **블루투스 마우스 DPI**: 태블릿에 연결한 마우스의 DPI (예: 1000)
- **미세 조정 배율**: 위 비율에 곱하는 값. 1.2면 20% 빠르게

적용 감도 = PC DPI ÷ 블루투스 DPI × 미세 조정 배율. DPI를 모르면 비워 두고 미세 조정 배율만 쓰세요. 소수점 이하 움직임도 버리지 않고 누적해서 느린 움직임도 정확합니다.

## 화면

| PC 설정 (다크) | PC 드라이버 오류 안내 |
| --- | --- |
| ![PC 설정](docs/images/pc-settings-dark.png) | ![드라이버 오류](docs/images/pc-driver-error-dark.png) |

![휴대폰 화면](docs/images/phone-screens.png)

## 문제 해결

| 증상 | 해결 |
| --- | --- |
| PC 앱: `Multiple instances of VHCI device interface found` | usbip-win2가 두 번 이상 설치된 상태입니다. 설정 → 앱에서 USBip를 제거하고, 관리자 명령 프롬프트에서 `pnputil /remove-device /deviceid ROOT\USBIP_WIN2\UDE /subtree`를 실행한 뒤 재부팅하고 한 번만 다시 설치하세요. 장치 관리자(보기 → 숨겨진 장치 표시)에서 하드웨어 ID가 `ROOT\USBIP_WIN2\UDE`인 장치가 하나만 있어야 합니다 |
| PC 앱: 가상 HID 드라이버 "미설치" | usbip-win2를 설치하세요. 다른 위치에 설치했다면 설정의 "usbip.exe 경로"를 지정하세요 |
| PC 앱: "태블릿 응답 없음" | 태블릿 앱에서 "시작"을 눌렀는지, 주소와 포트가 맞는지, 같은 Wi-Fi 또는 Tailscale에 연결되어 있는지 확인하세요 |
| 태블릿 앱: "준비 필요" | Shizuku가 실행 중인지(재부팅 후에는 다시 시작 필요), HIDway에 Shizuku 권한을 줬는지 확인하세요 |
| 태블릿 앱: 키보드·마우스 "없음" | 블루투스로 연결되어 있는지 확인하고 "다시 찾기"를 누르세요 |
| 다른 앱 입력 차단 "일부 실패" | 다른 앱이 이미 그 장치를 독점하고 있을 수 있습니다. 블루투스 연결을 끊었다가 다시 연결하세요 |
| 지연 시간이 큼 | 태블릿 Wi-Fi 절전 모드를 끄고, 가능하면 5 GHz Wi-Fi를 쓰세요 |

오류가 생기면 로그 화면에서 해당 줄을 더블클릭(모바일은 두 번 탭)해 복사하거나 "전체 복사"를 눌러 공유해 주세요.

## 보안 주의

- USB/IP에는 **인증과 암호화가 없습니다.** 릴레이가 켜져 있는 동안 같은 네트워크의 다른 기기도 포트 3240으로 이 키보드·마우스에 연결할 수 있습니다.
- 집 밖에서는 **Tailscale**처럼 암호화된 사설 네트워크를 쓰고, 공유기에서 3240 포트를 인터넷에 열지 마세요.
- 공용 Wi-Fi에서는 쓰지 않는 것이 좋습니다. 쓰지 않을 때는 태블릿 앱에서 "중지"하세요.

## 저장소 구성

| 경로 | 내용 |
| --- | --- |
| `core/` | Rust 코어. 입력 읽기(evdev), HID 리포트 변환, 키 매핑, USB 디스크립터, USB/IP 서버, `hidway` 명령줄 도구 |
| `pc/` | Windows PC 앱 (Tauri 2). `pc/src/backend/`는 화면과 분리된 로직(연결, usbip-win2, Tailscale, 설정, 로그), `pc/ui/`는 화면 |
| `android/` | Android 앱 (Kotlin). `core/` 패키지는 화면과 분리된 로직, `app/` 패키지는 Shizuku·서비스·WebView 연결, `assets/ui/`는 화면. 자세한 내용은 [android/README.md](android/README.md) |
| `design/` | (design/mockups 브랜치) 디자인 시안 6종 |
| `docs/images/` | README 스크린샷 |

### 동작 방식

1. Android 앱이 Shizuku(셸 권한)로 앱에 들어 있는 코어(`libhidway.so`)를 실행합니다: `hidway serve --json --wait`.
2. 코어가 `/dev/input/event*`에서 블루투스 키보드·마우스를 찾아 `EVIOCGRAB`로 독점하고, inotify로 새 장치를 즉시 감지합니다.
3. 입력 이벤트를 USB HID 리포트(키보드 8바이트 부트 리포트, 마우스 7바이트 리포트)로 바꿉니다.
4. USB/IP 1.1.1 서버가 이를 가상 USB 복합 장치(busid `1-1`)로 내보냅니다.
5. PC 앱이 usbip-win2의 `usbip attach -r <태블릿 IP> -b 1-1`로 장치를 붙이고, 상태를 감시해 끊기면 다시 붙입니다.

## 직접 빌드하기

### 공통

- [Rust](https://rustup.rs/) (stable)

```sh
cargo test                                   # core + pc 테스트
```

### Android 코어만 (명령줄 도구)

```sh
rustup target add aarch64-unknown-linux-musl
cargo build --release -p hidway-core --target aarch64-unknown-linux-musl
```

링커는 Rust에 포함된 `rust-lld`를 씁니다 (`.cargo/config.toml`). Android NDK가 필요 없습니다.

### PC 앱

```sh
cargo build --release -p hidway-pc           # Windows에서 빌드하면 hidway-pc.exe
```

Linux에서 Windows용으로 교차 빌드하려면 `x86_64-pc-windows-gnu` 타깃과 MinGW-w64가 필요합니다. Linux용으로 빌드할 때는 `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`가 필요합니다.

화면만 브라우저에서 보려면 `pc/ui/index.html?mock=connected`를 엽니다 (`disconnected`, `error`, `connecting`, `nodriver`, `vhci`, `&theme=dark`).

### Android 앱

JDK 17 이상, Android SDK(플랫폼 35)가 필요합니다. Android Studio로 `android/` 폴더를 열거나:

```sh
cd android
./gradlew assembleRelease        # app/build/outputs/apk/release/
./gradlew testReleaseUnitTest    # 앱 로직 단위 테스트
```

빌드 전에 Rust 코어를 자동으로 빌드합니다. Rust가 없으면 미리 빌드한 코어를 `android/app/src/main/jniLibs/arm64-v8a/libhidway.so`에 넣으세요.

### adb로 코어만 실행 (개발용)

```sh
adb push target/aarch64-unknown-linux-musl/release/hidway /data/local/tmp/
adb shell chmod 755 /data/local/tmp/hidway
adb shell /data/local/tmp/hidway list            # 입력 장치 목록
adb shell /data/local/tmp/hidway serve --demo    # 장치 없이 PC 쪽 시험 (포인터가 사각형으로 움직임)
adb shell /data/local/tmp/hidway serve --wait    # 블루투스 키보드·마우스를 찾아 전달
```

`serve` 옵션: `--port N`, `--scale X`, `--pc-dpi N --bt-dpi N`, `--no-grab`, `--wait`, `--json`, 장치 경로 직접 지정(`/dev/input/event12`).

## 알려진 제한

- USB VID/PID는 [pid.codes](https://pid.codes/)의 테스트 값(`1209:0001`)입니다.
- Android 앱은 arm64 기기만 지원합니다.
- PC 앱은 Windows + usbip-win2를 기준으로 만들었습니다. Linux PC에서는 `sudo modprobe vhci-hcd` 후 `usbip attach`를 직접 실행해야 합니다.
- 실행 파일과 APK는 코드 서명용 정식 인증서로 서명되지 않았습니다.

## 라이선스

[MIT](LICENSE)

HIDway는 다음 프로젝트를 사용하거나 함께 씁니다. 각 프로젝트의 라이선스를 따릅니다.

- [Shizuku](https://github.com/RikkaApps/Shizuku-API) (Android 앱에 포함된 API 라이브러리)
- [Tauri](https://tauri.app/) (PC 앱 프레임워크)
- [usbip-win2](https://github.com/vadimgrn/usbip-win2) (별도 설치, 포함하지 않음)
- [Tailscale](https://tailscale.com/) (선택, 별도 설치)
