const I = (id, cls = 'icon', extra = '') => `<svg class="${cls}" ${extra}><use href="#${id}"/></svg>`;
const typeIcon = { text: 'i-text', link: 'i-link', image: 'i-image', file: 'i-file', rich: 'i-rich', code: 'i-code' };
const appGlyph = {
  wechat: I('i-chat'), chrome: '', vscode: I('i-code'), finder: I('i-smile'), word: 'W',
  shot: I('i-image'), term: '>_', notes: '≡', figma: I('i-pen'), pw: I('i-lock'),
};
const appName = { wechat: '微信', chrome: 'Chrome', vscode: 'VS Code', finder: '访达', word: 'Word', shot: '截图', term: '终端', notes: '备忘录', figma: 'Figma', pw: '1Password' };
const appIcon = (app, type, sm) => `<div class="appi ${app} ${sm ? 'sm' : ''}">${appGlyph[app]}${type ? `<span class="tb ${type}">${I(typeIcon[type], '')}</span>` : ''}</div>`;

const THUMB = 'linear-gradient(135deg,#7b8cff 0%,#c38bff 50%,#ffb38a 100%)';
const HIST = [
  { app: 'wechat', t: 'text', title: '今天下午 3 点在 5 楼会议室讨论剪贴板工具的设计方案', time: '刚刚', size: '26 字' },
  { app: 'chrome', t: 'link', title: 'https://github.com/longbridge/gpui-component', time: '2 分钟前', size: 'github.com', star: true },
  { app: 'vscode', t: 'code', title: 'fn main() { Application::new().run(|cx: &mut App| { … }) }', mono: true, time: '5 分钟前', size: '3 行' },
  { app: 'shot', t: 'image', title: '图片 1440 × 900', time: '12 分钟前', size: '386 KB', thumb: true },
  { app: 'finder', t: 'file', title: '设计稿-v3.fig, 需求文档.docx', time: '20 分钟前', size: '2 个文件' },
  { app: 'word', t: 'rich', title: '季度报告：营收同比增长 32%，主要来自海外市场…', time: '1 小时前', size: '富文本' },
  { app: 'term', t: 'code', title: 'cargo build --release --target aarch64-apple-darwin', mono: true, time: '1 小时前', size: '1 行' },
];
const YEST = [
  { app: 'notes', t: 'text', title: '周末采购：牛奶、鸡蛋、咖啡豆、洗衣液', time: '昨天 21:14', size: '18 字' },
];

function row(it, i, o = {}) {
  const sel = o.sel === i ? 'sel' : '';
  const title = o.hl ? it.title.replace(new RegExp(o.hl, 'gi'), m => `<mark>${m}</mark>`) : it.title;
  const meta = it.tags
    ? `<span class="tags">${it.tags.map(t => `<span class="tag ${t[1] ? 'accent' : ''}">${t[0]}</span>`).join('')}</span><span>${it.sub}</span>`
    : `${appName[it.app]}<span class="dot">·</span>${it.time}<span class="dot">·</span>${it.size}`;
  return `<div class="item ${sel}">
    ${o.handle ? `<span class="handle">${I('i-grip', 'icon sm')}</span>` : ''}
    ${appIcon(it.app, it.t)}
    <div class="body"><div class="title ${it.mono ? 'mono' : ''}">${title}</div><div class="meta">${meta}</div></div>
    <div class="right">
      ${it.thumb ? `<div class="thumb-r" style="background:${THUMB}"></div>` : ''}
      ${it.star && !o.noStar ? I('i-star', 'icon sm star', 'style="fill:currentColor"') : ''}
      ${i < 9 ? `<span class="kbd idx">⌘${i + 1}</span>` : ''}
    </div></div>`;
}

const searchBar = (tab = 0, q = '') => `<div class="search">${I('i-search')}
  <input placeholder="${tab ? '搜索收藏…' : '搜索剪贴板历史…'}" value="${q}">
  <div class="seg"><span class="${tab ? '' : 'on'}">历史</span><span class="${tab ? 'on' : ''}">收藏</span></div></div>`;

const chips = (on = 0, extra = '') => {
  const list = ['全部', '文本', '链接', '图片', '文件'];
  return `<div class="bar2">${list.map((c, i) => `<span class="chip-f ${i === on ? 'on' : ''}">${c}</span>`).join('')}
  <span class="chip-f ${extra ? 'on' : ''}">${extra || I('i-filter', 'icon sm') + '来源应用'}</span><span class="sp"></span>
  <span class="icon-btn">${I('i-pause')}</span><span class="icon-btn">${I('i-gear')}</span></div>`;
};

const footer = (expanded, fav) => `<div class="footer">
  <span class="k"><span class="kbd">↵</span>粘贴</span><span class="k"><span class="kbd">⇧↵</span>纯文本</span>
  <span class="k"><span class="kbd">${fav ? '⌘E' : '⌘D'}</span>${fav ? '编辑' : '收藏'}</span>
  <span class="k"><span class="kbd">Space</span>${expanded ? '收起' : '预览'}</span>
  <span class="sp"></span><span class="k"><span class="kbd">Tab</span>${fav ? '历史' : '收藏'}</span><span class="k"><span class="kbd">Esc</span>关闭</span></div>`;

const desktopBg = (dark) => `
  <div class="blob" style="width:220px;height:220px;left:6%;top:14%;background:${dark ? '#3b4bd8' : '#8aa0ff'};opacity:.55"></div>
  <div class="blob" style="width:180px;height:180px;right:8%;bottom:10%;background:${dark ? '#d8603b' : '#ffae7a'};opacity:.55"></div>
  <div class="fw" style="left:3%;top:46%;width:300px;height:200px"><i style="top:36px;width:70%"></i><i style="top:54px"></i><i style="top:72px;width:50%"></i><i style="top:100px"></i><i style="top:118px;width:80%"></i></div>
  <div class="fw" style="right:4%;top:8%;width:280px;height:180px"><i style="top:36px"></i><i style="top:54px;width:60%"></i><i style="top:82px;width:75%"></i></div>`;

function listBlock(o = {}) {
  return `<div class="group-head">今天 <span class="n">· 24</span></div>
    <div class="list">${HIST.map((it, i) => row(it, i, o)).join('')}</div>
    ${o.more ? `<div class="group-head">昨天 <span class="n">· 31</span></div><div class="list">${YEST.map((it, i) => row(it, i + 7, o)).join('')}</div>` : ''}`;
}

/* ---------- P1a ---------- */
document.getElementById('p1a').innerHTML = desktopBg(false) + `
<div class="panel compact glass">${searchBar()}${chips()}
  <div class="main"><div class="col-list full">${listBlock({ sel: 0, more: true })}</div></div>${footer(false)}</div>`;

/* ---------- P1b ---------- */
document.getElementById('p1b').innerHTML = desktopBg(true) + `
<div class="panel glass">${searchBar()}${chips()}
  <div class="main"><div class="col-list">${listBlock({ sel: 3 })}</div>
    <div class="col-pv preview">
      <div class="pv-img"><div style="width:86%;aspect-ratio:16/10;border-radius:6px;background:${THUMB};box-shadow:0 6px 20px rgba(0,0,0,.3)"></div></div>
      <dl class="pv-meta">
        <dt>来源</dt><dd style="display:flex;align-items:center;gap:6px">${appIcon('shot', null, true)}截图</dd>
        <dt>时间</dt><dd>2026-12-06 14:20:41</dd>
        <dt>尺寸</dt><dd>1440 × 900 · PNG · 386 KB</dd>
        <dt>粘贴</dt><dd>2 次</dd>
      </dl>
      <div class="pv-actions"><span class="btn primary sm">${I('i-paste', 'icon sm')}粘贴</span><span class="btn secondary sm">${I('i-copy', 'icon sm')}仅复制</span><span style="flex:1"></span><span class="icon-btn">${I('i-star')}</span><span class="icon-btn">${I('i-trash')}</span></div>
    </div></div>${footer(true)}</div>`;

/* ---------- P1c ---------- */
const found = [HIST[1], { app: 'chrome', t: 'link', title: 'https://docs.rs/gpui/latest/gpui/', time: '昨天', size: 'docs.rs' }, { app: 'vscode', t: 'code', title: 'gpui = { git = "https://github.com/zed-industries/zed" }', mono: true, time: '3 天前', size: '1 行' }];
document.getElementById('p1c').innerHTML = desktopBg(false) + `
<div class="panel compact glass">${searchBar(0, 'gpui')}${chips(0, `${appIcon('chrome', null, true)}Chrome、VS Code`)}
  <div class="main"><div class="col-list full"><div class="group-head">3 条结果</div><div class="list">${found.map((it, i) => row(it, i, { sel: 0, hl: 'gpui' })).join('')}</div></div></div>
  ${footer(false)}
  <div class="pop" style="left:262px;top:90px"><div class="menu wide">
    <div class="search-mini">${I('i-search', 'icon sm')}筛选应用</div>
    <div class="mi hl">${appIcon('chrome', null, true)}Chrome<span class="cnt">✓ 412</span></div>
    <div class="mi">${appIcon('vscode', null, true)}VS Code<span class="cnt">✓ 238</span></div>
    <div class="mi">${appIcon('wechat', null, true)}微信<span class="cnt">301</span></div>
    <div class="mi">${appIcon('term', null, true)}终端<span class="cnt">96</span></div>
    <div class="mi">${appIcon('finder', null, true)}访达<span class="cnt">54</span></div>
    <div class="sep"></div><div class="mi" style="color:var(--text-2)">清除筛选</div>
  </div></div></div>`;

/* ---------- P1d ---------- */
document.getElementById('p1d').innerHTML = desktopBg(true) + `
<div class="panel compact glass">${searchBar()}
  <div class="banner">${I('i-pause', 'icon sm', 'style="color:var(--star)"')}已暂停记录 · 还剩 42 分钟<span class="sp"></span><span class="btn sm secondary">恢复</span></div>
  ${chips()}
  <div class="main"><div class="col-list full">${listBlock({ sel: 1 })}</div></div>${footer(false)}
  <div class="toast-wrap"><span class="toast">${I('i-info', 'icon sm warn')}当前窗口无法自动粘贴，已复制到剪贴板</span></div></div>`;

/* ---------- P2 ---------- */
const FAV = [
  { app: 'notes', t: 'text', title: '公司地址', tags: [['地址', 1]], sub: '上海市浦东新区张江路 88 号 5 楼', star: true },
  { app: 'vscode', t: 'code', title: 'Rust 错误处理模板', tags: [['代码']], sub: 'fn run() -> anyhow::Result<()> { … }', star: true },
  { app: 'wechat', t: 'text', title: '邮件签名', tags: [['签名'], ['工作', 1]], sub: '陈XX | 产品经理 | 138-xxxx-xxxx', star: true },
  { app: 'chrome', t: 'link', title: 'https://crates.io/crates/gpui', tags: [['文档']], sub: 'crates.io', star: true },
  { app: 'figma', t: 'image', title: 'Logo 透明底 512px', tags: [['素材']], sub: 'PNG · 512 × 512', star: true, thumb: true },
  { app: 'term', t: 'code', title: 'SSH 跳板机', tags: [['代码']], sub: 'ssh -J jump@10.0.0.1 deploy@10.0.1.12', star: true },
];
const favChips = (extra = '') => `<div class="bar2">
  <span class="chip-f on">全部 · 36</span><span class="chip-f">地址</span><span class="chip-f">代码片段</span><span class="chip-f">签名</span><span class="chip-f">素材</span>${extra}
  <span class="chip-f" style="padding:0 7px">${I('i-plus', 'icon sm')}</span><span class="sp"></span><span class="icon-btn">${I('i-gear')}</span></div>`;

document.getElementById('p2a').innerHTML = desktopBg(false) + `
<div class="panel compact glass">${searchBar(1)}${favChips()}
  <div class="main"><div class="col-list full"><div class="list" style="padding-top:6px">${FAV.map((it, i) => row(it, i, { sel: 1, handle: true, noStar: true })).join('')}</div></div></div>${footer(false, true)}</div>`;

document.getElementById('p2b').innerHTML = desktopBg(true) + `
<div class="panel compact glass">${searchBar(1)}${favChips('<span class="chip-f" style="border-color:var(--accent);color:var(--text);min-width:90px">工作流程<span style="width:1px;height:13px;background:var(--accent)"></span></span>')}
  <div class="main"><div class="col-list full"><div class="list" style="padding-top:6px">${FAV.map((it, i) => row(it, i, { sel: -1, handle: true, noStar: true })).join('')}</div></div></div>${footer(false, true)}
  <div class="pop" style="left:150px;top:88px"><div class="menu">
    <div class="mi hl">${I('i-edit', 'icon sm')}重命名</div>
    <div class="mi">${I('i-palette', 'icon sm')}颜色<span class="sc" style="display:flex;gap:4px"><i style="width:10px;height:10px;border-radius:50%;background:#6b7cff"></i><i style="width:10px;height:10px;border-radius:50%;background:#3cc287"></i><i style="width:10px;height:10px;border-radius:50%;background:#f5b83d"></i><i style="width:10px;height:10px;border-radius:50%;background:#f2555a"></i></span></div>
    <div class="mi">${I('i-grip', 'icon sm')}调整顺序</div>
    <div class="sep"></div>
    <div class="mi danger">${I('i-trash', 'icon sm')}删除分组…</div>
  </div></div></div>`;

/* ---------- P3 ---------- */
document.getElementById('p3').innerHTML = desktopBg(false) + `
<div class="panel compact glass">${searchBar(1)}${favChips()}
  <div class="main"><div class="col-list full"><div class="list" style="padding-top:6px">${FAV.map((it, i) => row(it, i, { sel: 1, handle: true, noStar: true })).join('')}</div></div></div>${footer(false, true)}
  <div class="sheet-ov"><div class="sheet">
    <div class="hd">${appIcon('vscode', 'code')}<b>编辑收藏</b><span class="icon-btn">${I('i-x')}</span></div>
    <div class="bd">
      <div class="field"><label>标题</label><input class="input focus" value="Rust 错误处理模板"></div>
      <div class="field"><label>内容</label><textarea>fn run() -> anyhow::Result&lt;()&gt; {
    let cfg = load_config().context("读取配置失败")?;
    start(cfg)?;
    Ok(())
}</textarea></div>
      <div class="row" style="gap:12px;flex-wrap:nowrap">
        <div class="field" style="flex:1"><label>分组</label><span class="select" style="width:100%">代码片段${I('i-chev', 'icon sm', 'style="color:var(--text-3)"')}</span></div>
        <div class="field" style="flex:1.4"><label>标签</label><div class="tag-input"><span class="tag accent">rust<span class="x">×</span></span><span class="tag">模板<span class="x">×</span></span>添加…</div></div>
      </div>
    </div>
    <div class="ft"><span class="btn danger-ghost sm">${I('i-trash', 'icon sm')}取消收藏</span><span class="sp"></span><span class="btn ghost">取消</span><span class="btn primary">保存 <span class="kbd" style="background:transparent;border-color:rgba(255,255,255,.4);color:#fff">⌘↵</span></span></div>
  </div></div></div>`;

/* ---------- P4 settings ---------- */
const setRow = (title, sub, ctl) => `<div class="set-row"><div class="l"><b>${title}</b>${sub ? `<span>${sub}</span>` : ''}</div>${ctl}</div>`;
const sel = (v, w = 150) => `<span class="select" style="width:${w}px">${v}${I('i-chev', 'icon sm', 'style="color:var(--text-3)"')}</span>`;
const hk = (...k) => `<span class="hotkey-input">${k.map(x => `<span class="kbd">${x}</span>`).join('')}</span>`;
const tg = (on) => `<span class="toggle ${on ? 'on' : ''}"></span>`;
const NAV = [['general', 'i-gear', '通用'], ['keys', 'i-key', '快捷键'], ['storage', 'i-db', '历史与存储'], ['privacy', 'i-shield', '隐私'], ['look', 'i-palette', '外观'], ['about', 'i-info', '关于']];
const PAGES = {
  general: `<div><h5>启动</h5><div class="set-group">${setRow('开机自启', '', tg(1))}${setRow('启动时显示托盘图标', '', tg(1))}</div></div>
    <div><h5>粘贴</h5><div class="set-group">${setRow('选中后', '自动粘贴失败时会降级为复制', `<div class="seg sm"><span class="on">自动粘贴</span><span>只复制</span></div>`)}${setRow('粘贴后移到最前', '', tg(1))}${setRow('默认粘贴为纯文本', '开启后 ↵ 与 ⇧↵ 互换', tg(0))}</div></div>
    <div><h5>语言</h5><div class="set-group">${setRow('界面语言', '', sel('跟随系统'))}</div></div>`,
  keys: `<div><h5>全局快捷键</h5><div class="set-group">${setRow('打开历史', '', hk('⌥', 'Z'))}${setRow('打开收藏', '', hk('⌥', 'X'))}${setRow('暂停 / 恢复记录', '未设置', `<span class="hotkey-input recording">请按下组合键…</span>`)}</div>
    <div class="note" style="margin:6px 2px 0">⌥Z / ⌥X 会占用 Ω、≈ 两个特殊字符的输入。Windows 下 Alt+Z 可能与 NVIDIA 浮层冲突。</div></div>
    <div><h5>面板内（只读）</h5><div class="set-group">${setRow('粘贴 / 纯文本', '', `<span class="row" style="gap:4px"><span class="kbd">↵</span><span class="kbd">⇧↵</span></span>`)}${setRow('快速粘贴第 N 条', '', `<span class="kbd">⌘1–9</span>`)}${setRow('收藏 / 编辑 / 删除', '', `<span class="row" style="gap:4px"><span class="kbd">⌘D</span><span class="kbd">⌘E</span><span class="kbd">⌫</span></span>`)}</div></div>`,
  storage: `<div><h5>保留策略</h5><div class="set-group">${setRow('最多保留', '收藏不计入', sel('5,000 条', 130))}${setRow('保留时长', '', sel('30 天', 130))}${setRow('单条大小上限', '超过则不记录', sel('10 MB', 130))}${setRow('记录图片 / 文件', '', `<span class="row" style="gap:10px">${tg(1)}${tg(1)}</span>`)}</div></div>
    <div><h5>存储</h5><div class="set-group">${setRow('占用 186 MB', '文本 12 MB · 图片 168 MB · 图标 6 MB', `<div class="storage-bar"><i style="width:7%;background:var(--t-text)"></i><i style="width:62%;background:var(--t-image)"></i><i style="width:4%;background:var(--t-file)"></i></div>`)}${setRow('备份', 'zip：JSON + 图片', `<span class="row" style="gap:6px"><span class="btn secondary sm">导入…</span><span class="btn secondary sm">导出…</span></span>`)}${setRow('清空历史', '收藏不受影响', `<span class="btn danger-ghost sm">${I('i-trash', 'icon sm')}清空</span>`)}</div></div>`,
  privacy: `<div><h5>敏感内容</h5><div class="set-group">${setRow('跳过密码类内容', '密码管理器标记为隐藏/临时的内容', tg(1))}${setRow('锁屏时暂停记录', '', tg(1))}</div></div>
    <div><h5>应用黑名单 · 来自这些应用的复制不记录</h5><div class="set-group">
      ${setRow(`<span class="bl-item">${appIcon('pw', null, true)}1Password</span>`, '', `<span class="icon-btn">${I('i-x')}</span>`)}
      ${setRow(`<span class="bl-item">${appIcon('term', null, true)}终端</span>`, '', `<span class="icon-btn">${I('i-x')}</span>`)}
      <div class="set-row"><span class="btn ghost sm">${I('i-plus', 'icon sm')}从运行中的应用添加…</span></div></div></div>`,
  look: `<div><h5>主题</h5><div class="set-group">${setRow('外观', '', `<div class="seg sm"><span>浅色</span><span>深色</span><span class="on">跟随系统</span></div>`)}${setRow('毛玻璃背景', '仅 macOS；关闭可略降 GPU 占用', tg(1))}${setRow('强调色', '', `<span class="row" style="gap:6px">${['#4C5FF5', '#0E9F8E', '#E8780C', '#D63E7A', '#6B7280'].map((c, i) => `<i style="width:18px;height:18px;border-radius:50%;background:${c};${i ? '' : 'box-shadow:0 0 0 2px var(--bg-elev),0 0 0 3.5px ' + c}"></i>`).join('')}</span>`)}</div></div>
    <div><h5>面板</h5><div class="set-group">${setRow('默认展开预览', '关闭时按 Space 展开', tg(0))}${setRow('显示来源应用图标', '', tg(1))}${setRow('弹出位置', '', sel('光标所在屏幕居中'))}</div></div>`,
  about: `<div style="display:flex;flex-direction:column;align-items:center;gap:8px;padding:30px 0 10px;text-align:center">
      <div class="onboard"><div class="logo">${I('i-paste', '')}</div></div><b style="font-size:16px">clipx</b><span class="note">版本 1.0.0 (2026-12) · Rust + gpui</span>
      <span class="row" style="gap:8px;justify-content:center;margin-top:6px"><span class="btn secondary sm">检查更新</span><span class="btn ghost sm">打开数据目录</span><span class="btn ghost sm">打开日志</span></span></div>`,
};
document.getElementById('p4').innerHTML = desktopBg(false) + `
<div class="win settings"><div class="tbar">设置</div><div class="body">
  <nav>${NAV.map(([k, ic, n], i) => `<a data-k="${k}" class="${i ? '' : 'on'}">${I(ic)}${n}</a>`).join('')}</nav>
  <div class="content">${NAV.map(([k], i) => `<div class="sp-page ${i ? '' : 'on'}" data-k="${k}">${PAGES[k]}</div>`).join('')}</div>
</div></div>`;
document.querySelectorAll('.settings nav a').forEach(a => a.onclick = () => {
  document.querySelectorAll('.settings nav a').forEach(x => x.classList.toggle('on', x === a));
  document.querySelectorAll('.settings .sp-page').forEach(p => p.classList.toggle('on', p.dataset.k === a.dataset.k));
});

/* ---------- P5 ---------- */
document.getElementById('p5').innerHTML = desktopBg(false) + `
<div class="win onboard"><div class="tbar">欢迎使用 clipx</div><div class="ob-body">
  <div class="logo">${I('i-paste', '')}</div>
  <h3>几步完成设置</h3>
  <p>clipx 在后台记录你复制的内容，按快捷键随时找回并直接粘贴。所有数据只保存在本机。</p>
  <div class="steps">
    <div class="step done"><span class="n">✓</span><div class="t"><b>快捷键</b><span>⌥Z 打开历史 · ⌥X 打开收藏</span></div><span class="btn ghost sm">修改</span></div>
    <div class="step cur"><span class="n">2</span><div class="t"><b>允许辅助功能</b><span>用于把内容直接粘贴到当前应用；未授权时只复制</span></div><span class="btn primary sm">打开系统设置</span></div>
    <div class="step"><span class="n">3</span><div class="t"><b>开机自启</b><span>登录后自动在后台运行</span></div>${tg(1)}</div>
  </div>
  <div class="row" style="width:100%;margin-top:10px"><span class="btn ghost">稍后</span><span style="flex:1"></span><div class="dots"><i></i><i class="on"></i><i></i></div><span style="flex:1"></span><span class="btn secondary" disabled>完成</span></div>
</div></div>
<div style="position:relative;z-index:2;width:270px">
  <div class="menubar"><span>周日 14:32</span><span class="ti">${I('i-paste', 'icon sm')}</span></div>
  <div class="tray" style="margin-left:24px;margin-top:4px">
    <div class="mi dis">最近复制</div>
    <div class="mi">今天下午 3 点在 5 楼会议室讨…</div>
    <div class="mi">https://github.com/longbridge/…</div>
    <div class="mi">fn main() { Application::new…</div>
    <div class="sep"></div>
    <div class="mi hl">打开历史<span class="sc">⌥Z</span></div>
    <div class="mi">打开收藏<span class="sc">⌥X</span></div>
    <div class="sep"></div>
    <div class="mi">暂停记录<span class="sc">▸</span></div>
    <div class="mi">设置…<span class="sc">⌘,</span></div>
    <div class="sep"></div>
    <div class="mi">退出 clipx<span class="sc">⌘Q</span></div>
  </div>
</div>`;

/* theme */
document.querySelectorAll('#themeSeg span').forEach(s => s.onclick = () => {
  document.querySelectorAll('#themeSeg span').forEach(x => x.classList.toggle('on', x === s));
  document.documentElement.dataset.theme = s.dataset.t;
});
