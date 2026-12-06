# HIDway

Android 폰(태블릿)에 블루투스로 연결한 키보드·마우스를 Wi-Fi로 PC에 넘겨, PC에서는 **직접 꽂힌 USB 키보드·마우스**로 인식되게 하는 프로젝트입니다. VirtualHere와 같은 USB/IP 방식을 쓰지만, 실제 USB 장치 대신 폰이 만든 가상 HID 장치를 공유합니다.

```
BT 키보드·마우스 → Android (/dev/input 읽기 → HID 리포트 → USB/IP 서버) → Wi-Fi TCP 3240 → Windows (usbip-win2) → USB HID 장치
```

현재 단계는 **PoC**입니다. `core/`의 Rust 코어와 명령줄 도구 `hidway`만 있고, Android 앱(Kotlin + Shizuku)은 다음 단계입니다.

## 구성

| 경로 | 내용 |
| --- | --- |
| `core/src/evdev.rs` | `/dev/input/event*` 열거·읽기, 블루투스 장치 판별, 입력 독점(grab) |
| `core/src/keymap.rs` | Linux 키 코드 → USB HID 사용 코드 (한/영 → LANG1, 한자 → LANG2) |
| `core/src/hid.rs` | 입력 → HID 리포트 변환, 눌린 키 해제, 마우스 감도 배율 |
| `core/src/descriptors.rs` | 가상 복합 장치(키보드 + 마우스)의 USB·HID 디스크립터 |
| `core/src/usbip.rs` | USB/IP 서버 (프로토콜 1.1.1) |
| `core/src/main.rs` | `hidway` 명령줄 도구 |

## 빌드

```sh
cargo test                                               # 단위 + 종단 테스트
rustup target add aarch64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl   # Android용 정적 바이너리
```

결과물: `target/aarch64-unknown-linux-musl/release/hidway`

## 폰에서 실행 (adb)

```sh
adb push hidway /data/local/tmp/
adb shell chmod 755 /data/local/tmp/hidway
adb shell /data/local/tmp/hidway list          # 입력 장치 목록
adb shell /data/local/tmp/hidway serve --demo  # 장치 없이 PC 쪽 시험: 포인터가 사각형으로 움직임
adb shell /data/local/tmp/hidway serve         # 블루투스 키보드·마우스를 자동으로 찾아 전달
```

옵션: `--port N`, `--scale X`, `--pc-dpi N --bt-dpi N`(감도 맞추기), `--no-grab`, `--wait`(장치가 없어도 실행하고 나중에 연결된 장치를 자동으로 사용), `--json`(앱용 JSON 출력), 장치 경로 직접 지정(`/dev/input/event12`).

Android 앱은 [android/README.md](android/README.md)를 보세요.

## PC에서 연결 (Windows)

1. [usbip-win2](https://github.com/vadimgrn/usbip-win2/releases)를 설치합니다.
2. 관리자 권한 터미널에서:
   ```
   usbip list -r <폰 IP>
   usbip attach -r <폰 IP> -b 1-1
   ```
3. 장치 관리자에 "HID 키보드 장치"와 "HID 규격 마우스"가 생기면 성공입니다. 분리는 `usbip detach -p <포트>`.

Linux PC에서는 `sudo modprobe vhci-hcd` 후 같은 `usbip attach` 명령을 씁니다.

## 주의

- VID/PID는 pid.codes의 테스트 값(1209:0001)입니다. 배포 전에 정식 PID로 바꿔야 합니다.
- USB/IP에는 인증·암호화가 없습니다. 같은 집 Wi-Fi 안에서만 쓰고, 인터넷에 포트를 열지 마세요.
