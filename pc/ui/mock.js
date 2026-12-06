// Browser preview only. Inside the app `window.__TAURI__` exists and this
// file does nothing. Opening ui/index.html in a browser shows the screen with
// sample data: add ?mock=connected | disconnected | error | connecting | nodriver | vhci
// and &theme=dark to see each state.
'use strict';
(function () {
  if (window.__TAURI__) return;
  const q = new URLSearchParams(location.search);
  let mode = q.get('mock') || 'connected';
  const now = Date.now();
  const settings = { host: '100.101.24.7', port: 3240, minimize_to_tray: true, auto_reconnect: true, theme: q.get('theme') || 'system', usbip_path: '' };
  const logs = [
    { time: now - 4000, level: 'error', message: '연결이 끊겼습니다' },
    { time: now - 9000, level: 'warn', message: '지연 시간이 깁니다: 58 ms. 태블릿 Wi-Fi 절전 모드를 확인하세요' },
    { time: now - 60000, level: 'info', message: '연결됨: 100.101.24.7:3240 (busid 1-1)' },
    { time: now - 62000, level: 'info', message: '태블릿 응답 확인: 100.101.24.7:3240' },
    { time: now - 63000, level: 'info', message: '가상 HID 드라이버(usbip) 정상' },
    { time: now - 64000, level: 'info', message: 'Tailscale 연결됨 (이 PC: 100.64.0.2)' },
  ];
  function status() {
    const on = mode === 'connected';
    const reachable = mode !== 'error';
    const driver = mode === 'vhci'
      ? { state: 'error', detail: '가상 HID 드라이버(VHCI)가 두 개 이상 설치되어 있습니다. 장치 관리자에서 [보기 > 숨겨진 장치 표시]를 켜고 USBip VHCI 장치를 모두 제거한 뒤, usbip-win2를 다시 설치하고 재부팅하세요. (error: Multiple instances of VHCI device interface found.)' }
      : mode === 'nodriver'
      ? { state: 'not_installed', detail: 'usbip 실행 실패: 지정된 파일을 찾을 수 없습니다' }
      : { state: 'ready', attached: on ? [{ port: '0', host: settings.host, remote_port: 3240, busid: '1-1' }] : [] };
    return {
      version: '0.1.0',
      link: mode === 'nodriver' || mode === 'vhci' ? 'disconnected' : mode,
      link_detail: mode === 'error' ? '태블릿에 연결할 수 없습니다 (100.101.24.7:3240): 연결 시간 초과' : mode === 'connecting' ? '연결하는 중' : null,
      connected_since: on ? now - 754000 : null,
      host: settings.host, port: settings.port,
      tailscale: { state: 'running', self_ip: '100.64.0.2', peer_name: 'Y700', peer_online: reachable },
      driver,
      tablet_reachable: reachable,
      tablet_error: reachable ? null : '태블릿에 연결할 수 없습니다 (100.101.24.7:3240): 연결 시간 초과',
      remote: reachable ? { busid: '1-1', vendor: 0x1209, product: 1, has_keyboard: true, has_mouse: true } : null,
      latency_ms: reachable ? 4.2 : null,
      latency_history: reachable ? [5, 4, 6, 4, 5, 3, 4, 7, 5, 4, 4, 5, 3, 4, 6, 4, 5, 4] : [],
      keyboard: !reachable ? 'missing' : on ? 'active' : 'available',
      mouse: !reachable ? 'missing' : on ? 'active' : 'available',
      warnings: 1, errors: mode === 'error' ? 1 : 0,
    };
  }
  window.hidwayMock = async function (cmd, args) {
    await new Promise((r) => setTimeout(r, 120));
    switch (cmd) {
      case 'get_status': return status();
      case 'get_logs': return mode === 'error' ? logs : logs.slice(2);
      case 'get_settings': return Object.assign({}, settings);
      case 'save_settings': Object.assign(settings, args.settings); return status();
      case 'connect': mode = 'connected'; return status();
      case 'disconnect': mode = 'disconnected'; return status();
      case 'clear_logs': logs.length = 0; return null;
      default: return status();
    }
  };
})();
