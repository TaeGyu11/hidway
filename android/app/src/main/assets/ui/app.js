// HIDway Android UI. Only presentation lives here: every action goes to the
// Kotlin app logic through the HIDwayBridge, and every value shown comes from
// its status (same structure as the PC app's ui/app.js).
'use strict';

const api = window.HIDwayBridge
  ? (cmd, args) => {
      const r = JSON.parse(window.HIDwayBridge.call(cmd, JSON.stringify(args || {})));
      return r.error ? Promise.reject(new Error(r.error)) : Promise.resolve(r.ok);
    }
  : window.hidwayMock;
const $ = (id) => document.getElementById(id);

let status = null;
let settings = null;
let busy = false;
let view = 'dashboard';

// ------------------------------------------------------------------ theme

const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
function systemDark() {
  return status && typeof status.system_dark === 'boolean' ? status.system_dark : darkQuery.matches;
}
function applyTheme() {
  const choice = settings ? settings.theme : 'system';
  const dark = choice === 'dark' || (choice === 'system' && systemDark());
  const next = dark ? 'dark' : 'light';
  if (document.documentElement.dataset.theme === next) return;
  document.documentElement.dataset.theme = next;
  // Let Android colour the status and navigation bars to match.
  const bg = getComputedStyle(document.documentElement).getPropertyValue('--bg').trim();
  if (window.HIDwayBridge) api('theme', { dark, background: bg }).catch(() => {});
}
darkQuery.addEventListener('change', applyTheme);
window.hidwayThemeChanged = () => poll();

// ------------------------------------------------------------------ helpers

function setPill(el, tone, text) {
  if (el.dataset.tone === tone && el.textContent === text) return;
  el.className = 'pill ' + tone;
  el.dataset.tone = tone;
  el.textContent = text;
  flash(el);
}

/** Sets text and fades it in once when it actually changed. */
function setText(el, text) {
  if (el.textContent === text) return;
  el.textContent = text;
  flash(el);
}

function flash(el) {
  el.classList.remove('changed');
  void el.offsetWidth; // restart the animation
  el.classList.add('changed');
}

function icon(name) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg'); svg.setAttribute('class', 'icon');
  const use = document.createElementNS(ns, 'use'); use.setAttribute('href', '#i-' + name);
  svg.append(use);
  return svg;
}

async function copyText(text) {
  if (window.HIDwayBridge) return api('copy', { text });
  try { await navigator.clipboard.writeText(text); return; } catch { /* browser preview fallback */ }
  const ta = document.createElement('textarea');
  ta.value = text; ta.style.position = 'fixed'; ta.style.opacity = '0';
  document.body.append(ta); ta.select();
  const ok = document.execCommand('copy');
  ta.remove();
  if (!ok) throw new Error('copy failed');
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

const times = (x) => (Math.round(x * 100) / 100).toFixed(2) + '×';

// ------------------------------------------------------------------ status → screen

const SERVER = {
  stopped:  { tone: 'idle', kpi: '중지됨' },
  starting: { tone: 'busy', kpi: '시작 중' },
  running:  { tone: 'ok',   kpi: '실행 중' },
  stopping: { tone: 'busy', kpi: '중지 중' },
  error:    { tone: 'err',  kpi: '오류' },
};

const PRIV = {
  ready:         { tone: 'ok',  kpi: '허용됨', pill: 'Shizuku 실행 중' },
  no_permission: { tone: 'err', kpi: '필요',   pill: '권한 허용 필요', action: ['권한 허용', 'request_shizuku'] },
  not_running:   { tone: 'err', kpi: '꺼짐',   pill: 'Shizuku 실행 필요', action: ['Shizuku 열기', 'open_shizuku'] },
  not_installed: { tone: 'err', kpi: '미설치', pill: 'Shizuku 설치 필요', action: ['설치하기', 'open_shizuku'] },
  unsupported:   { tone: 'err', kpi: '구버전', pill: 'Shizuku 업데이트 필요', action: ['Shizuku 열기', 'open_shizuku'] },
};

/** One line that always says what is going on and what to do next. */
function bannerFor(s) {
  const p = PRIV[s.privilege.state];
  const srv = s.server.state;
  if (srv === 'error') return { tone: 'err', title: '오류', msg: s.server.detail || '릴레이가 멈췄습니다. 로그를 확인하세요' };
  if (s.privilege.state !== 'ready' && srv !== 'running') return { tone: 'err', title: '준비 필요', msg: s.privilege.detail, action: p.action };
  if (srv === 'starting') return { tone: 'busy', title: '시작하는 중', msg: '코어를 실행하고 있습니다' };
  if (srv === 'stopping') return { tone: 'busy', title: '중지하는 중', msg: '' };
  if (srv === 'running' && s.exclusive === 'partial') return { tone: 'busy', title: '입력 차단 일부 실패', msg: '일부 장치를 독점하지 못해 스트리밍 앱 등 다른 앱에도 입력이 들어갈 수 있습니다. 로그를 확인하세요' };
  if (srv === 'running' && s.pc) return { tone: 'ok', title: '연결됨', msg: `키보드와 마우스 입력을 PC(${s.pc.peer.split(':')[0]})로만 보내고 있습니다` };
  if (srv === 'running' && s.server.waiting) return { tone: 'busy', title: 'PC 연결 대기', msg: '블루투스 키보드나 마우스를 태블릿에 연결하세요' };
  if (srv === 'running') return { tone: 'busy', title: 'PC 연결 대기', msg: 'PC의 HIDway에서 Connect를 누르세요' };
  return { tone: 'idle', title: '중지됨', msg: '시작을 누르면 PC가 이 태블릿의 키보드와 마우스를 쓸 수 있습니다' };
}

function renderStatus(s) {
  status = s;
  applyTheme();
  $('version').textContent = 'v' + s.version;
  const srv = SERVER[s.server.state] || SERVER.stopped;
  const priv = PRIV[s.privilege.state] || PRIV.not_running;

  const b = bannerFor(s);
  const banner = $('banner');
  banner.className = 'banner ' + b.tone;
  banner.querySelector('.dot').className = 'dot ' + b.tone;
  $('banner-title').className = b.tone;
  setText($('banner-title'), b.title);
  setText($('banner-msg'), b.msg || '');
  const act = $('banner-action');
  act.hidden = !b.action;
  if (b.action) { act.textContent = b.action[0]; act.dataset.cmd = b.action[1]; }

  // Start/Stop mirrors the relay state.
  const on = ['running', 'starting', 'stopping'].includes(s.server.state);
  const btn = $('run-btn');
  const working = busy || s.server.state === 'starting' || s.server.state === 'stopping';
  btn.disabled = working || (!on && s.privilege.state !== 'ready');
  btn.className = 'btn big ' + (on ? 'danger' : 'primary');
  const want = (working ? 'spin' : on ? 'stop' : 'play');
  if (btn.dataset.state !== want) {
    btn.dataset.state = want;
    btn.replaceChildren();
    if (working) { const sp = document.createElement('span'); sp.className = 'spinner'; btn.append(sp); }
    else btn.append(icon(on ? 'stop' : 'play'));
    const label = document.createElement('span'); label.textContent = on ? '중지' : '시작'; btn.append(label);
  }

  // KPIs
  setText($('k-server'), srv.kpi);
  setPill($('k-server-pill'), srv.tone, s.server.state === 'error' ? '로그 확인' : `포트 ${s.network.port}`);

  if (s.pc) {
    setText($('k-pc'), '연결됨');
    setPill($('k-pc-pill'), 'ok', s.pc.peer.split(':')[0]);
  } else {
    setText($('k-pc'), s.server.state === 'running' ? '대기' : '-');
    setPill($('k-pc-pill'), s.server.state === 'running' ? 'busy' : 'idle', s.server.state === 'running' ? '연결 기다리는 중' : '릴레이 꺼짐');
  }

  setText($('k-priv'), priv.kpi);
  setPill($('k-priv-pill'), priv.tone, priv.pill);

  if (s.pc && s.pc.since) { $('k-uptime').textContent = duration(Date.now() - s.pc.since); $('k-uptime-meta').textContent = clock(s.pc.since) + '부터'; }
  else { setText($('k-uptime'), '-'); $('k-uptime-meta').textContent = 'PC와 연결되어 있지 않음'; }

  // Devices
  const DEV = {
    active: ['ok', '전달 중'], ready: ['busy', 'PC 대기'], available: ['idle', '연결 가능'],
    warn: ['warn', '확인 필요'], missing: ['idle', '없음'],
  };
  const sub = (d, what) => {
    if (d.state === 'missing') return s.privilege.state === 'ready' ? '블루투스로 태블릿에 연결하세요' : 'Shizuku 권한이 있어야 찾을 수 있습니다';
    let t = d.name || what;
    if (d.state === 'warn' && d.detail) t += ' · ' + d.detail;
    return t;
  };
  setPill($('d-kbd'), ...DEV[s.keyboard.state]);
  setPill($('d-mouse'), ...DEV[s.mouse.state]);
  let kbd = sub(s.keyboard, '키보드');
  if (s.keyboard.state === 'active' && s.leds) {
    const on = [s.leds.caps && 'Caps Lock', s.leds.num && 'Num Lock'].filter(Boolean);
    if (on.length) kbd += ' · ' + on.join(', ');
  }
  $('d-kbd-sub').textContent = kbd;
  $('d-mouse-sub').textContent = sub(s.mouse, '마우스');

  // Exclusive use: other apps (remote streaming clients) must not get the input.
  const EX = {
    on:      ['ok',   '차단 중',   '입력은 PC로만 갑니다. 스트리밍 앱은 이 입력을 받지 않습니다'],
    partial: ['warn', '일부 실패', '독점하지 못한 장치가 있어 다른 앱에도 입력이 갈 수 있습니다'],
    off:     ['warn', '꺼짐',     '설정에서 장치 독점 사용이 꺼져 있어 스트리밍 앱에도 입력이 갑니다'],
    idle:    ['idle', '대기',     '릴레이를 시작하면 장치를 독점합니다'],
  };
  const ex = EX[s.exclusive] || EX.idle;
  setPill($('excl-pill'), ex[0], ex[1]);
  setText($('excl-sub'), ex[2]);

  // Sensitivity summary
  $('sens-value').textContent = times(s.scale);
  if (settings) {
    $('sens-sub').textContent = settings.pc_dpi > 0 && settings.bt_dpi > 0
      ? `PC ${settings.pc_dpi} DPI ÷ 블루투스 ${settings.bt_dpi} DPI${settings.fine_tune !== 1 ? ` × ${settings.fine_tune}` : ''}`
      : 'DPI를 입력하면 PC 마우스와 같은 감도로 맞춥니다';
  }

  // Addresses for the PC
  const addr = (id, ip) => {
    const el = $(id);
    el.textContent = ip ? `${ip}:${s.network.port}` : '없음';
    el.classList.toggle('none', !ip);
    document.querySelector(`[data-copy="${id}"]`).hidden = !ip;
  };
  addr('a-wifi', s.network.wifi);
  addr('a-ts', s.network.tailscale);

  // Tailscale card
  const ts = $('ts-state');
  if (s.network.tailscale) { ts.className = 'ok'; setText(ts, '● 연결됨'); $('ts-sub').textContent = s.network.tailscale; }
  else { ts.className = 'idle'; ts.textContent = '○ 사용 안 함'; $('ts-sub').textContent = '같은 Wi-Fi에서는 없어도 됩니다'; }

  // Error badge in the menu
  $('nav-errors').hidden = s.errors === 0;
  $('nav-errors').textContent = s.errors;
}

const logLine = (e) => `${clock(e.time)} ${e.level.toUpperCase()} ${e.message}`;

function renderLogs(entries) {
  // Re-render only when something changed, so a selection survives polling.
  const key = entries.length + ':' + (entries[0] ? entries[0].time + entries[0].message : '');
  if (renderLogs.key === key) return;
  renderLogs.key = key;
  const fill = (ul, list) => {
    ul.innerHTML = '';
    if (!list.length) { const li = document.createElement('li'); li.className = 'empty'; li.textContent = '로그가 없습니다'; ul.append(li); return; }
    for (const e of list) {
      const li = document.createElement('li'); li.className = e.level;
      const t = document.createElement('time'); t.textContent = clock(e.time);
      const b = document.createElement('b'); b.textContent = e.level.toUpperCase();
      const m = document.createElement('span'); m.textContent = e.message;
      li.dataset.line = logLine(e);
      li.append(t, b, m); ul.append(li);
    }
  };
  fill($('log-recent'), entries.slice(0, 20));
  fill($('log-full'), entries);
  renderLogs.last = entries;
}

function fillSettings(s) {
  settings = s;
  $('s-pcdpi').value = s.pc_dpi || '';
  $('s-btdpi').value = s.bt_dpi || '';
  $('s-fine').value = s.fine_tune;
  $('s-port').value = s.port;
  $('s-grab').checked = s.grab;
  $('s-theme').value = s.theme;
  updateScalePreview();
  applyTheme();
}

// ------------------------------------------------------------------ settings form

function readInt(id, min, max, allowEmpty) {
  const el = $(id);
  const raw = el.value.trim();
  if (allowEmpty && raw === '') { el.removeAttribute('aria-invalid'); return 0; }
  const v = Number(raw);
  if (!Number.isInteger(v) || v < min || v > max) { el.setAttribute('aria-invalid', 'true'); return null; }
  el.removeAttribute('aria-invalid');
  return v;
}

function readForm() {
  const pc = readInt('s-pcdpi', 1, 50000, true);
  const bt = readInt('s-btdpi', 1, 50000, true);
  const port = readInt('s-port', 1, 65535, false);
  const fineEl = $('s-fine');
  const fine = Number(fineEl.value.trim() || '1');
  const fineOk = Number.isFinite(fine) && fine > 0.05 && fine <= 20;
  fineEl.toggleAttribute('aria-invalid', !fineOk);
  const errors = [];
  if (pc === null || bt === null) errors.push('DPI는 1~50000 사이의 숫자로 입력하세요');
  else if ((pc > 0) !== (bt > 0)) errors.push('PC 마우스와 블루투스 마우스 DPI를 둘 다 입력하거나 둘 다 비워 두세요');
  if (port === null) errors.push('포트는 1~65535 사이의 숫자여야 합니다');
  if (!fineOk) errors.push('미세 조정 배율은 0.05보다 크고 20 이하여야 합니다');
  return {
    errors,
    value: { pc_dpi: pc || 0, bt_dpi: bt || 0, fine_tune: fineOk ? fine : 1, port: port || 0, grab: $('s-grab').checked, theme: $('s-theme').value },
  };
}

function updateScalePreview() {
  const { value: v } = readForm();
  const scale = v.pc_dpi > 0 && v.bt_dpi > 0 ? (v.pc_dpi / v.bt_dpi) * v.fine_tune : v.fine_tune;
  $('s-scale').textContent = times(scale);
}
['s-pcdpi', 's-btdpi', 's-fine'].forEach((id) => $(id).addEventListener('input', updateScalePreview));

$('settings-form').addEventListener('submit', async (ev) => {
  ev.preventDefault();
  const { errors, value } = readForm();
  if (errors.length) { toast(errors[0], true); return; }
  try {
    const running = status && status.server.state === 'running';
    fillSettings(await api('save_settings', { settings: value }));
    toast(running ? '저장했습니다. 새 설정으로 다시 시작합니다' : '설정을 저장했습니다');
    await poll();
  } catch (e) { toast(String(e.message || e), true); }
});
$('s-reset').addEventListener('click', () => { document.querySelectorAll('[aria-invalid]').forEach((e) => e.removeAttribute('aria-invalid')); fillSettings(settings); });
$('s-theme').addEventListener('change', () => { settings = Object.assign({}, settings, { theme: $('s-theme').value }); applyTheme(); });

// ------------------------------------------------------------------ actions

async function poll() {
  try {
    renderStatus(await api('get_status'));
    renderLogs(await api('get_logs'));
  } catch (e) { toast(String(e.message || e), true); }
}

$('run-btn').addEventListener('click', async () => {
  if (busy || !status) return;
  const on = ['running', 'starting'].includes(status.server.state);
  busy = true; renderStatus(status);
  try {
    await api(on ? 'stop' : 'start');
  } catch (e) {
    toast(String(e.message || e), true);
  } finally {
    // The service starts or stops in the background; the next polls show it.
    setTimeout(() => { busy = false; poll(); }, 600);
  }
});

$('banner-action').addEventListener('click', (e) => api(e.currentTarget.dataset.cmd).catch((err) => toast(String(err.message || err), true)));
$('scan-btn').addEventListener('click', async () => { await api('scan'); toast('입력 장치를 다시 찾는 중입니다'); setTimeout(poll, 1500); });

document.querySelectorAll('[data-copy]').forEach((b) => b.addEventListener('click', async () => {
  const text = $(b.dataset.copy).textContent;
  try { await copyText(text); toast(`${text} 복사했습니다`); } catch { toast('복사할 수 없습니다', true); }
}));

$('only-problems').addEventListener('change', (e) => $('log-full').classList.toggle('only-problems', e.target.checked));
$('clear-logs').addEventListener('click', async () => { await api('clear_logs'); await poll(); });
$('copy-logs').addEventListener('click', async () => {
  const onlyProblems = $('only-problems').checked;
  const list = (renderLogs.last || []).filter((e) => !onlyProblems || e.level !== 'info');
  try { await copyText(list.map(logLine).join('\n')); toast(`로그 ${list.length}줄을 복사했습니다`); } catch { toast('복사할 수 없습니다', true); }
});

// Double-tap (or double-click) a log line to copy it.
for (const ul of [$('log-recent'), $('log-full')]) {
  ul.addEventListener('dblclick', async (ev) => {
    const li = ev.target.closest('li[data-line]');
    if (!li) return;
    window.getSelection().removeAllRanges();
    try {
      await copyText(li.dataset.line);
      li.classList.add('copied');
      setTimeout(() => li.classList.remove('copied'), 1200);
    } catch { toast('복사할 수 없습니다', true); }
  });
}

// ------------------------------------------------------------------ tooltips
// Tap an (i) icon to show its explanation; tap anywhere else to hide it.

const tip = $('tooltip');
let tipFor = null;
function showTip(el) {
  tipFor = el;
  tip.textContent = el.dataset.tip;
  tip.hidden = false;
  const r = el.getBoundingClientRect(), t = tip.getBoundingClientRect();
  const x = Math.min(Math.max(8, r.left + r.width / 2 - t.width / 2), innerWidth - t.width - 8);
  let y = r.bottom + 8;
  if (y + t.height > innerHeight - 70) y = r.top - t.height - 8;
  tip.style.left = x + 'px'; tip.style.top = y + 'px';
  requestAnimationFrame(() => tip.classList.add('show'));
}
function hideTip() { tipFor = null; tip.classList.remove('show'); tip.hidden = true; }
document.addEventListener('click', (ev) => {
  const el = ev.target.closest('i.info[data-tip]');
  if (el && el !== tipFor) { hideTip(); showTip(el); ev.preventDefault(); return; }
  hideTip();
});
document.addEventListener('scroll', hideTip, true);
document.addEventListener('contextmenu', (ev) => { if (!ev.target.closest('input, .log, code')) ev.preventDefault(); });

// ------------------------------------------------------------------ navigation

function show(name) {
  if (name !== view) { const el = $('view-' + name); el.classList.remove('enter'); void el.offsetWidth; el.classList.add('enter'); }
  view = name;
  hideTip();
  for (const v of ['dashboard', 'logs', 'settings']) $('view-' + v).hidden = v !== name;
  document.querySelectorAll('.nav').forEach((n) => {
    if (n.dataset.view === name) n.setAttribute('aria-current', 'page'); else n.removeAttribute('aria-current');
  });
  if (name === 'settings' && settings) fillSettings(settings);
  document.querySelector('main').scrollTop = 0;
}
document.querySelectorAll('[data-view]').forEach((b) => b.addEventListener('click', () => show(b.dataset.view)));
document.querySelectorAll('[data-goto]').forEach((b) => b.addEventListener('click', () => show(b.dataset.goto)));
// Android back button: go back to the dashboard first.
window.hidwayBack = () => { if (view !== 'dashboard') { show('dashboard'); return true; } return false; };

// ------------------------------------------------------------------ start

(async () => {
  try { fillSettings(await api('get_settings')); } catch (e) { toast(String(e.message || e), true); }
  const start = new URLSearchParams(location.search).get('view');
  if (start) show(start);
  await poll();
  setInterval(poll, 1000);
})();
