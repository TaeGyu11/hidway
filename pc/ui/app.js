// HIDway UI. Only presentation lives here: every action goes to the Rust
// backend through `invoke`, and every value shown comes from its status.
'use strict';

const api = window.__TAURI__ ? window.__TAURI__.core.invoke : window.hidwayMock;
const $ = (id) => document.getElementById(id);

let status = null;
let settings = null;
let busy = false;
let view = 'dashboard';

// ------------------------------------------------------------------ theme

const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
function applyTheme() {
  const choice = settings ? settings.theme : 'system';
  const dark = choice === 'dark' || (choice === 'system' && darkQuery.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
}
darkQuery.addEventListener('change', applyTheme);

// ------------------------------------------------------------------ helpers

function setPill(el, tone, text) {
  el.className = 'pill ' + tone;
  el.textContent = text;
}

function toast(text, isError) {
  const t = $('toast');
  t.textContent = text;
  t.className = 'toast show' + (isError ? ' error' : '');
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { t.className = 'toast'; }, isError ? 5000 : 2500);
}

function clock(ms) {
  const d = new Date(ms), p = (n) => String(n).padStart(2, '0');
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

function duration(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
  return h ? `${h}시간 ${m}분` : m ? `${m}분 ${r}초` : `${r}초`;
}

// ------------------------------------------------------------------ status → screen

const LINK = {
  connected:    { tone: 'ok',   title: '연결됨',      kpi: '연결됨' },
  connecting:   { tone: 'busy', title: '연결하는 중', kpi: '연결 중' },
  error:        { tone: 'err',  title: '오류',        kpi: '오류' },
  disconnected: { tone: 'idle', title: '연결 안 됨',  kpi: '대기' },
};

function renderStatus(s) {
  status = s;
  $('version').textContent = 'v' + s.version;
  let link = LINK[s.link];
  // A broken driver is an error even before connecting.
  if (s.link === 'disconnected' && s.driver.state === 'error') link = Object.assign({}, link, { tone: 'err', title: '드라이버 오류' });

  // Banner: one line that always says what is going on and what to do.
  const banner = $('banner');
  banner.className = 'banner ' + link.tone;
  banner.querySelector('.dot').className = 'dot ' + link.tone;
  $('banner-title').className = link.tone;
  $('banner-title').textContent = link.title;
  let msg = '';
  if (s.link === 'connected') msg = `태블릿의 키보드와 마우스가 이 PC에 USB 장치로 연결되어 있습니다 (${s.host}:${s.port})`;
  else if (s.link === 'connecting') msg = s.link_detail || '';
  else if (s.link === 'error') msg = s.link_detail || '';
  else if (!s.host) msg = '태블릿 IP를 입력하고 Connect를 누르세요';
  else if (s.driver.state === 'error') msg = s.driver.detail;
  else if (s.driver.state !== 'ready') msg = '가상 HID 드라이버(usbip-win2)를 먼저 설치하세요';
  else if (!s.tablet_reachable) msg = s.tablet_error || '태블릿이 응답하지 않습니다. 태블릿에서 hidway serve가 실행 중인지 확인하세요';
  else msg = 'Connect를 누르면 태블릿의 입력 장치를 가져옵니다';
  $('banner-msg').textContent = msg;

  // Connect button mirrors the link state.
  const btn = $('conn-btn');
  const attached = s.link === 'connected' || s.link === 'connecting' || s.link === 'error';
  btn.disabled = busy || s.link === 'connecting';
  btn.className = 'btn ' + (attached ? 'danger' : 'primary');
  btn.innerHTML = '';
  if (busy || s.link === 'connecting') { const sp = document.createElement('span'); sp.className = 'spinner'; btn.append(sp); }
  btn.append(document.createTextNode(attached ? 'Disconnect' : 'Connect'));
  $('host').disabled = $('port').disabled = attached;

  // KPI: link
  $('k-link').textContent = link.kpi;
  if (s.link === 'connected') setPill($('k-link-pill'), 'ok', 'busid ' + (s.remote ? s.remote.busid : '1-1'));
  else if (s.tablet_reachable) setPill($('k-link-pill'), 'idle', '태블릿 응답 있음');
  else setPill($('k-link-pill'), s.host ? 'warn' : 'idle', s.host ? '태블릿 응답 없음' : 'IP 미설정');

  // KPI: driver
  const d = s.driver;
  if (d.state === 'ready') { $('k-driver').textContent = '정상'; setPill($('k-driver-pill'), 'ok', `가상 장치 ${d.attached.length}개 연결`); }
  else if (d.state === 'not_installed') { $('k-driver').textContent = '미설치'; setPill($('k-driver-pill'), 'err', 'usbip-win2 필요'); }
  else { $('k-driver').textContent = '오류'; setPill($('k-driver-pill'), 'err', '설치 확인 필요'); }
  $('k-driver-pill').title = d.detail || '';

  // KPI: latency + sparkline
  $('k-latency').innerHTML = '';
  $('k-latency').append(document.createTextNode(s.latency_ms == null ? '- ' : Math.round(s.latency_ms) + ' '));
  const small = document.createElement('small'); small.textContent = 'ms'; $('k-latency').append(small);
  const h = s.latency_history;
  if (h.length > 1) {
    const max = Math.max(10, ...h);
    $('spark').setAttribute('points', h.map((v, i) => `${(i / (h.length - 1)) * 100},${24 - (v / max) * 22}`).join(' '));
  } else {
    $('spark').setAttribute('points', '');
  }

  // KPI: uptime
  if (s.connected_since) { $('k-uptime').textContent = duration(Date.now() - s.connected_since); $('k-uptime-meta').textContent = clock(s.connected_since) + '부터'; }
  else { $('k-uptime').textContent = '-'; $('k-uptime-meta').textContent = '연결되어 있지 않음'; }

  // Devices
  const DEV = { active: ['ok', '전달 중'], available: ['idle', '연결 가능'], missing: ['idle', '없음'] };
  setPill($('d-kbd'), ...DEV[s.keyboard]);
  setPill($('d-mouse'), ...DEV[s.mouse]);
  const src = s.remote ? `태블릿 ${s.host} · HID 부트 키보드` : '태블릿에서 찾지 못함';
  $('d-kbd-sub').textContent = src;
  $('d-mouse-sub').textContent = s.remote ? `태블릿 ${s.host} · 16비트 상대 좌표` : '태블릿에서 찾지 못함';

  // Tailscale card
  const t = s.tailscale;
  const ts = $('ts-state');
  if (t.state === 'running') {
    ts.className = 'ok'; ts.textContent = '● 연결됨';
    const peer = t.peer_name ? `${s.host} · ${t.peer_name}${t.peer_online === false ? ' (오프라인)' : ''}` : `이 PC ${t.self_ip}`;
    $('ts-sub').textContent = peer;
  } else if (t.state === 'stopped') { ts.className = 'warn'; ts.textContent = '● 꺼짐'; $('ts-sub').textContent = t.backend; }
  else { ts.className = 'idle'; ts.textContent = '○ 사용 안 함'; $('ts-sub').textContent = '같은 Wi-Fi에서는 없어도 됩니다'; }

  // Error badge in the menu
  const n = s.errors;
  $('nav-errors').hidden = n === 0;
  $('nav-errors').textContent = n;
}

function renderLogs(entries) {
  const fill = (ul, list) => {
    ul.innerHTML = '';
    if (!list.length) { const li = document.createElement('li'); li.className = 'empty'; li.textContent = '로그가 없습니다'; ul.append(li); return; }
    for (const e of list) {
      const li = document.createElement('li'); li.className = e.level;
      const t = document.createElement('time'); t.textContent = clock(e.time);
      const b = document.createElement('b'); b.textContent = e.level.toUpperCase();
      const m = document.createElement('span'); m.textContent = e.message;
      li.append(t, b, m); ul.append(li);
    }
  };
  fill($('log-recent'), entries.slice(0, 30));
  fill($('log-full'), entries);
  renderLogs.last = entries;
}

function fillSettings(s) {
  settings = s;
  $('s-host').value = s.host; $('s-port').value = s.port;
  $('s-reconnect').checked = s.auto_reconnect; $('s-tray').checked = s.minimize_to_tray;
  $('s-theme').value = s.theme; $('s-usbip').value = s.usbip_path;
  $('tray-quick').checked = s.minimize_to_tray;
  if (document.activeElement !== $('host')) $('host').value = s.host;
  if (document.activeElement !== $('port')) $('port').value = s.port;
  applyTheme();
}

// ------------------------------------------------------------------ actions

async function poll() {
  try {
    renderStatus(await api('get_status'));
    renderLogs(await api('get_logs'));
  } catch (e) { toast(String(e), true); }
}

function readPort(el) {
  const p = Number(el.value.trim());
  if (!Number.isInteger(p) || p < 1 || p > 65535) { el.setAttribute('aria-invalid', 'true'); throw new Error('포트는 1~65535 사이의 숫자여야 합니다'); }
  el.removeAttribute('aria-invalid');
  return p;
}

$('conn-form').addEventListener('submit', async (ev) => {
  ev.preventDefault();
  if (busy || !status) return;
  const attached = status.link === 'connected' || status.link === 'error';
  busy = true; renderStatus(status);
  try {
    if (attached) {
      renderStatus(await api('disconnect'));
      toast('연결을 해제했습니다');
    } else {
      const host = $('host').value.trim();
      if (!host) { $('host').setAttribute('aria-invalid', 'true'); throw new Error('태블릿 IP를 입력하세요'); }
      $('host').removeAttribute('aria-invalid');
      renderStatus(await api('connect', { host, port: readPort($('port')) }));
      toast('연결되었습니다');
      fillSettings(await api('get_settings'));
    }
  } catch (e) {
    toast(String(e.message || e), true);
  } finally {
    busy = false;
    await poll();
  }
});

async function saveSettings(patch) {
  const next = Object.assign({}, settings, patch);
  try {
    renderStatus(await api('save_settings', { settings: next }));
    fillSettings(await api('get_settings'));
    return true;
  } catch (e) { toast(String(e.message || e), true); return false; }
}

$('settings-form').addEventListener('submit', async (ev) => {
  ev.preventDefault();
  let port;
  try { port = readPort($('s-port')); } catch (e) { toast(e.message, true); return; }
  const ok = await saveSettings({
    host: $('s-host').value.trim(), port, auto_reconnect: $('s-reconnect').checked,
    minimize_to_tray: $('s-tray').checked, theme: $('s-theme').value, usbip_path: $('s-usbip').value.trim(),
  });
  if (ok) toast('설정을 저장했습니다');
});
$('s-reset').addEventListener('click', () => fillSettings(settings));
$('s-theme').addEventListener('change', () => { settings = Object.assign({}, settings, { theme: $('s-theme').value }); applyTheme(); });
$('tray-quick').addEventListener('change', (e) => saveSettings({ minimize_to_tray: e.target.checked }));

$('only-problems').addEventListener('change', (e) => $('log-full').classList.toggle('only-problems', e.target.checked));
$('clear-logs').addEventListener('click', async () => { await api('clear_logs'); await poll(); });
$('copy-logs').addEventListener('click', async () => {
  const text = (renderLogs.last || []).map((e) => `${clock(e.time)} ${e.level.toUpperCase()} ${e.message}`).join('\n');
  try { await navigator.clipboard.writeText(text); toast('로그를 복사했습니다'); } catch { toast('복사할 수 없습니다', true); }
});

// ------------------------------------------------------------------ navigation

function show(name) {
  view = name;
  for (const v of ['dashboard', 'logs', 'settings']) $('view-' + v).hidden = v !== name;
  document.querySelectorAll('.nav').forEach((n) => n.toggleAttribute('aria-current', n.dataset.view === name));
  document.querySelectorAll('.nav[aria-current]').forEach((n) => n.setAttribute('aria-current', 'page'));
  if (name === 'settings' && settings) fillSettings(settings);
}
document.querySelectorAll('[data-view]').forEach((b) => b.addEventListener('click', () => show(b.dataset.view)));
document.querySelectorAll('[data-goto]').forEach((b) => b.addEventListener('click', () => show(b.dataset.goto)));

// ------------------------------------------------------------------ start

(async () => {
  try { fillSettings(await api('get_settings')); } catch (e) { toast(String(e), true); }
  const start = new URLSearchParams(location.search).get('view');
  if (start) show(start);
  await poll();
  setInterval(poll, 1500);
  setInterval(() => { if (status && status.connected_since) renderStatus(status); }, 1000);
})();
