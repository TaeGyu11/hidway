// Browser preview only. Inside the app `window.HIDwayBridge` exists and this
// file does nothing. Opening ui/index.html in a browser shows the screen with
// sample data: add ?mock=connected | waiting | stopped | nopriv | error | starting | partial
// and &theme=dark to see each state.
'use strict';
(function () {
  if (window.HIDwayBridge) return;
  const q = new URLSearchParams(location.search);
  const mode = q.get('mock') || 'connected';
  const now = Date.now();
  let settings = { port: 3240, grab: true, pc_dpi: 1600, bt_dpi: 1000, fine_tune: 1, theme: q.get('theme') || 'system', scale: 1.6 };
  const logs = [
    { time: now - 3000, level: 'info', message: 'PC 연결됨: 100.88.12.5:51234' },
    { time: now - 40000, level: 'info', message: '장치 연결: MX Keys Mini (키보드)' },
    { time: now - 41000, level: 'info', message: '장치 연결: MX Anywhere 3S (마우스)' },
    { time: now - 42000, level: 'info', message: 'PC 연결을 기다리는 중 (0.0.0.0:3240)' },
    { time: now - 43000, level: 'info', message: '릴레이 시작 (포트 3240, 감도 1.60배)' },
    { time: now - 50000, level: 'info', message: 'HIDway 0.1.0 시작' },
  ];
  if (mode === 'error') logs.unshift({ time: now - 1000, level: 'error', message: 'cannot listen on port 3240: Address already in use' });
  const dev = (name, kind, state) => ({ path: '/dev/input/event' + (kind === 'keyboard' ? 7 : 8), name, kind, state, detail: '' });
  function status() {
    const running = ['connected', 'waiting', 'partial'].includes(mode);
    const pc = mode === 'connected' || mode === 'partial' ? { peer: '100.88.12.5:51234', since: now - 754000 } : null;
    const devState = mode === 'connected' || mode === 'partial' ? 'active' : running ? 'ready' : mode === 'nopriv' ? 'missing' : 'available';
    return {
      version: '0.1.0',
      server: { state: running ? 'running' : mode === 'error' ? 'error' : mode === 'starting' ? 'starting' : 'stopped',
        detail: mode === 'error' ? 'cannot listen on port 3240: Address already in use' : '', since: running ? now - 43000 : null, waiting: false },
      pc,
      privilege: mode === 'nopriv' ? { state: 'no_permission', detail: 'HIDway에 Shizuku 권한을 허용하세요' } : { state: 'ready', detail: 'Shizuku 권한 있음' },
      network: { wifi: '192.168.219.118', tailscale: mode === 'stopped' ? null : '100.101.24.7', port: settings.port },
      devices: mode === 'nopriv' ? [] : [dev('MX Keys Mini', 'keyboard', 'grabbed'), dev('MX Anywhere 3S', 'mouse', 'grabbed')],
      keyboard: devState === 'missing' ? { state: 'missing', name: '' } : { state: devState, name: 'MX Keys Mini' },
      mouse: devState === 'missing' ? { state: 'missing', name: '' } : { state: devState, name: 'MX Anywhere 3S' },
      exclusive: mode === 'partial' ? 'partial' : running ? (settings.grab ? 'on' : 'off') : 'idle',
      leds: { num: false, caps: mode === 'connected', scroll: false },
      scale: settings.pc_dpi && settings.bt_dpi ? settings.pc_dpi / settings.bt_dpi * settings.fine_tune : settings.fine_tune,
      errors: mode === 'error' ? 1 : 0,
      system_dark: window.matchMedia('(prefers-color-scheme: dark)').matches,
    };
  }
  window.hidwayMock = async function (cmd, args) {
    switch (cmd) {
      case 'get_status': return status();
      case 'get_logs': return logs;
      case 'get_settings': return settings;
      case 'save_settings': settings = Object.assign({}, args.settings); return settings;
      case 'clear_logs': logs.length = 0; return null;
      default: return null;
    }
  };
})();
