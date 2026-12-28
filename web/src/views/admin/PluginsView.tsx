import { useEffect, useState, type ReactNode } from "react";
import { endpoints } from "../../endpoints";
import { ICheck, IClose, IRefresh, ISearch, ISettings } from "../../icons";
import type { PluginConfigField, PluginDto, PluginHealthResult, PluginStoreSource, PluginUpdateItem } from "../../types";
import { handleAdminError, toast } from "./AdminLayout";

const TYPE_LABEL: Record<string, string> = { metadata: "刮削器", notification: "通知", general: "通用" };

function typeLabel(type: string): string {
  return TYPE_LABEL[type] || type || "插件";
}

function errorMessage(e: unknown, fallback: string): string {
  return e instanceof Error ? e.message : fallback;
}

function optionsOf(field: PluginConfigField): { label: string; value: string }[] {
  return (field.options || []).map((o) =>
    typeof o === "string" ? { label: o, value: o } : { label: o.label || o.value, value: o.value },
  );
}

function Modal({ title, onClose, children, wide }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div className="modal-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className={"modal-card" + (wide ? " modal-card-wide" : "")} role="dialog" aria-modal="true" aria-label={title}>
        <div className="modal-head">
          <h2>{title}</h2>
          <button className="bz-mini-btn" type="button" aria-label="关闭" onClick={onClose}><IClose width={15} height={15} /></button>
        </div>
        {children}
      </div>
    </div>
  );
}

function PluginIcon({ plugin }: { plugin: PluginDto }) {
  return (
    <div className="plugin-icon" aria-hidden="true">
      <span className="plugin-icon-fallback">{plugin.name.slice(0, 1).toUpperCase() || "P"}</span>
      {plugin.iconUrl ? <img src={plugin.iconUrl} alt="" onError={(e) => e.currentTarget.remove()} /> : null}
    </div>
  );
}

type CardProps = {
  plugin: PluginDto;
  mode: "store" | "installed";
  busy: boolean;
  onInstall: (p: PluginDto) => void;
  onManage: (p: PluginDto) => void;
  onConfigure: (p: PluginDto) => void;
  onToggle: (p: PluginDto, enabled: boolean) => void;
  onDiagnostics: (p: PluginDto) => void;
  onUninstall: (p: PluginDto) => void;
};

function PluginCard({ plugin, mode, busy, onInstall, onManage, onConfigure, onToggle, onDiagnostics, onUninstall }: CardProps) {
  const capabilities = (plugin.capabilities || []).slice(0, 4);
  return (
    <article className="plugin-card surface">
      <div className="plugin-card-top">
        <PluginIcon plugin={plugin} />
        <div className="plugin-card-head">
          <div className="plugin-title-row">
            <h3 title={plugin.name}>{plugin.name}</h3>
            <span className="plugin-version">v{plugin.version || "—"}</span>
          </div>
          <div className="plugin-badges">
            <span className="bz-badge">{plugin.category || "插件"}</span>
            <span className="bz-badge muted">{typeLabel(plugin.type)}</span>
            {plugin.hasUpdate ? <span className="bz-badge warn">可更新</span> : null}
            {plugin.installed ? <span className={"bz-badge " + (plugin.enabled ? "ok" : "muted")}>{plugin.enabled ? "已启用" : "已停用"}</span> : <span className="bz-badge muted">未安装</span>}
            {plugin.installed && !plugin.configured ? <span className="bz-badge warn">待配置</span> : null}
          </div>
        </div>
      </div>
      <p className="plugin-desc">{plugin.description || "暂无插件说明。"}</p>
      <div className="plugin-meta">
        {plugin.author ? <span>作者：{plugin.author}</span> : null}
        <span>ID：{plugin.id}</span>
      </div>
      {capabilities.length > 0 ? (
        <div className="plugin-tags">{capabilities.map((c) => <span key={c} className="plugin-tag">{c}</span>)}</div>
      ) : null}
      <div className="plugin-card-actions">
        {mode === "store" ? (
          plugin.installed ? (
            <>
              <span className="bz-badge ok"><ICheck width={12} height={12} />已安装</span>
              <button className="bz-mini-btn" type="button" disabled={busy} onClick={() => onConfigure(plugin)}>配置</button>
              <button className="bz-mini-btn" type="button" onClick={() => onManage(plugin)}>管理</button>
            </>
          ) : (
            <button className="btn btn-primary btn-sm" type="button" disabled={busy || !plugin.available} onClick={() => onInstall(plugin)}>
              {busy ? "安装中…" : "安装"}
            </button>
          )
        ) : (
          <>
            <label className="plugin-toggle">
              <input type="checkbox" role="switch" checked={plugin.enabled} disabled={busy}
                onChange={(e) => onToggle(plugin, e.target.checked)} />
              <span>{plugin.enabled ? "启用" : "禁用"}</span>
            </label>
            <button className="bz-mini-btn" type="button" onClick={() => onConfigure(plugin)}>配置</button>
            <button className="bz-mini-btn" type="button" onClick={() => onDiagnostics(plugin)}>健康检查</button>
            <button className="bz-mini-btn" type="button" onClick={() => onDiagnostics(plugin)}>日志</button>
            <button className="bz-mini-btn danger" type="button" disabled={busy} onClick={() => onUninstall(plugin)}>卸载</button>
          </>
        )}
      </div>
    </article>
  );
}

type Diagnostics = {
  plugin: PluginDto;
  checking: boolean;
  logsLoading: boolean;
  health?: PluginHealthResult;
  logs?: string[];
  logsError?: string;
};

export default function PluginsView() {
  const [tab, setTab] = useState<"store" | "installed">("store");
  const [storeItems, setStoreItems] = useState<PluginDto[]>([]);
  const [installedItems, setInstalledItems] = useState<PluginDto[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState("");
  const [saving, setSaving] = useState(false);

  const [storeModal, setStoreModal] = useState(false);
  const [storeForm, setStoreForm] = useState<PluginStoreSource>({ url: "", enabled: false });
  const [updatesModal, setUpdatesModal] = useState(false);
  const [updates, setUpdates] = useState<PluginUpdateItem[]>([]);
  const [updatesLoading, setUpdatesLoading] = useState(false);

  const [configPlugin, setConfigPlugin] = useState<PluginDto | null>(null);
  const [configValues, setConfigValues] = useState<Record<string, unknown>>({});
  const [diag, setDiag] = useState<Diagnostics | null>(null);

  async function loadAll(qText = query) {
    setLoading(true);
    try {
      const [store, installed] = await Promise.all([
        endpoints.plugins({ q: qText || undefined, pageSize: 200 }),
        endpoints.installedPlugins(),
      ]);
      setStoreItems(store.items || []);
      setInstalledItems(installed.items || []);
    } catch (e) {
      handleAdminError(e, "无法加载插件列表");
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    const timer = window.setTimeout(() => { void loadAll(query); }, query ? 250 : 0);
    return () => window.clearTimeout(timer);
  }, [query]);

  async function openStoreModal() {
    setStoreModal(true);
    try {
      const res = await endpoints.pluginStore();
      setStoreForm({ url: res.url || "", enabled: Boolean(res.enabled) });
    } catch (e) {
      handleAdminError(e, "无法获取插件商店来源");
    }
  }

  async function saveStore(e: React.FormEvent) {
    e.preventDefault();
    setSaving(true);
    try {
      const res = await endpoints.updatePluginStore({ url: storeForm.url.trim(), enabled: storeForm.enabled });
      setStoreForm({ url: res.url || "", enabled: Boolean(res.enabled) });
      setStoreModal(false);
      toast("插件商店来源已保存");
      await loadAll();
    } catch (err) {
      handleAdminError(err, "保存插件商店来源失败");
    } finally {
      setSaving(false);
    }
  }

  async function openUpdates() {
    setUpdatesModal(true);
    setUpdatesLoading(true);
    try {
      const res = await endpoints.checkPluginUpdates();
      setUpdates(res.items || []);
    } catch (e) {
      handleAdminError(e, "检查更新失败");
    } finally {
      setUpdatesLoading(false);
    }
  }

  async function install(p: PluginDto) {
    setBusyId(p.id);
    try {
      await endpoints.installPlugin({ id: p.id });
      toast("已安装插件「" + p.name + "」");
      await loadAll();
    } catch (e) {
      handleAdminError(e, "安装插件失败");
    } finally {
      setBusyId("");
    }
  }

  async function toggleEnabled(p: PluginDto, enabled: boolean) {
    setBusyId(p.id);
    try {
      await endpoints.setPluginEnabled(p.id, enabled);
      toast((enabled ? "已启用 " : "已停用 ") + p.name);
      await loadAll();
    } catch (e) {
      handleAdminError(e, "切换插件状态失败");
    } finally {
      setBusyId("");
    }
  }

  function openConfig(p: PluginDto) {
    const initial: Record<string, unknown> = {};
    (p.configFields || []).forEach((f) => {
      const saved = p.config ? p.config[f.key] : undefined;
      initial[f.key] = saved !== undefined && saved !== null ? saved : (f.default ?? (f.type === "checkbox" ? false : ""));
    });
    setConfigValues(initial);
    setConfigPlugin(p);
  }

  function setConfigValue(key: string, value: unknown) {
    setConfigValues((prev) => ({ ...prev, [key]: value }));
  }

  async function saveConfig(e: React.FormEvent) {
    e.preventDefault();
    if (!configPlugin) return;
    const payload: Record<string, unknown> = {};
    for (const f of configPlugin.configFields || []) {
      const raw = configValues[f.key];
      if (f.type === "checkbox") {
        payload[f.key] = Boolean(raw);
      } else if (f.type === "number") {
        const text = String(raw ?? "").trim();
        if (text === "") {
          if (f.required) { toast("请填写 " + f.label); return; }
          payload[f.key] = f.default ?? 0;
        } else {
          const num = Number(text);
          if (!Number.isFinite(num)) { toast(f.label + " 必须是数字"); return; }
          payload[f.key] = num;
        }
      } else {
        const text = String(raw ?? "").trim();
        if (text === "" && f.sensitive && configPlugin.config && configPlugin.config[f.key]) continue;
        if (text === "" && f.required) { toast("请填写 " + f.label); return; }
        payload[f.key] = text;
      }
    }
    setSaving(true);
    try {
      await endpoints.putPluginConfig(configPlugin.id, payload);
      toast("插件配置已保存");
      setConfigPlugin(null);
      await loadAll();
    } catch (err) {
      handleAdminError(err, "保存插件配置失败");
    } finally {
      setSaving(false);
    }
  }

  async function openDiagnostics(p: PluginDto) {
    setDiag({ plugin: p, checking: true, logsLoading: true });
    const [health, logs] = await Promise.allSettled([
      endpoints.checkPluginHealth(p.id),
      endpoints.pluginLogs(p.id, 100),
    ]);
    setDiag({
      plugin: p,
      checking: false,
      logsLoading: false,
      health: health.status === "fulfilled" ? health.value : { ok: false, message: errorMessage(health.reason, "健康检查失败") },
      logs: logs.status === "fulfilled" ? (logs.value.lines || []) : [],
      logsError: logs.status === "rejected" ? errorMessage(logs.reason, "读取日志失败") : undefined,
    });
    if (health.status === "rejected") handleAdminError(health.reason, "健康检查失败");
    if (logs.status === "rejected") handleAdminError(logs.reason, "读取插件日志失败");
  }

  async function uninstall(p: PluginDto) {
    if (!window.confirm("确定卸载插件「" + p.name + "」吗？其配置与运行日志将一并移除。")) return;
    setBusyId(p.id);
    try {
      await endpoints.uninstallPlugin(p.id);
      toast("已卸载插件「" + p.name + "」");
      await loadAll();
    } catch (e) {
      handleAdminError(e, "卸载插件失败");
    } finally {
      setBusyId("");
    }
  }

  const shown = tab === "store" ? storeItems : installedItems;
  const updatable = updates.filter((u) => u.updateAvailable);

  return (
    <div className="admin-plugins">
      <div className="page-head admin-page-head">
        <div className="admin-head-title">
          <span className="eyebrow">BZMEDIA / EXTENSIONS</span>
          <h1>插件库</h1>
        </div>
        <div className="admin-head-actions">
          <button className="btn btn-ghost" type="button" onClick={() => void openUpdates()}><IRefresh width={16} height={16} />检查更新</button>
          <button className="btn btn-secondary" type="button" onClick={() => void openStoreModal()}><ISettings width={16} height={16} />插件商店来源</button>
        </div>
      </div>

      <div className="admin-body">
        <div className="admin-pill-tabs" role="tablist" aria-label="插件管理视图">
          <button type="button" role="tab" aria-current={tab === "store" ? "true" : undefined}
            className={"chip" + (tab === "store" ? " active" : "")} onClick={() => setTab("store")}>
            插件商店 {storeItems.length}
          </button>
          <button type="button" role="tab" aria-current={tab === "installed" ? "true" : undefined}
            className={"chip" + (tab === "installed" ? " active" : "")} onClick={() => setTab("installed")}>
            已安装管理 {installedItems.length}
          </button>
        </div>

        {tab === "store" ? (
          <form className="admin-filter-bar" onSubmit={(e) => { e.preventDefault(); void loadAll(query); }}>
            <div className="admin-search">
              <ISearch width={16} height={16} />
              <input className="bz-input" type="search" placeholder="搜索插件名称、描述或 ID" aria-label="搜索插件"
                value={query} onChange={(e) => setQuery(e.target.value)} />
            </div>
            <button className="btn btn-secondary btn-sm" type="submit">搜索</button>
          </form>
        ) : null}

        {loading && shown.length === 0 ? <div className="state-box"><p>正在加载插件…</p></div> : null}
        {!loading && shown.length === 0 ? (
          <div className="state-box" role="status">
            <h3>{tab === "store" ? "暂无可用插件" : "尚未安装插件"}</h3>
            <p>{tab === "store" ? "可在「插件商店来源」中配置索引地址，或直接安装本地插件目录。" : "从插件商店安装插件后，可在此管理启停、配置与诊断。"}</p>
          </div>
        ) : null}

        {shown.length > 0 ? (
          <div className="plugin-grid">
            {shown.map((p) => (
              <PluginCard key={p.id} plugin={p} mode={tab} busy={busyId === p.id}
                onInstall={(x) => void install(x)}
                onManage={() => setTab("installed")}
                onConfigure={openConfig}
                onToggle={(x, enabled) => void toggleEnabled(x, enabled)}
                onDiagnostics={(x) => void openDiagnostics(x)}
                onUninstall={(x) => void uninstall(x)} />
            ))}
          </div>
        ) : null}
      </div>

      {storeModal ? (
        <Modal title="插件商店来源" onClose={() => setStoreModal(false)}>
          <form className="modal-form" onSubmit={(e) => void saveStore(e)}>
            <label htmlFor="store-url">索引地址（HTTPS index.json 或本地 plugins/index.json）</label>
            <input id="store-url" className="bz-input" type="text" placeholder="https://example.com/plugins/index.json"
              value={storeForm.url} onChange={(e) => setStoreForm((s) => ({ ...s, url: e.target.value }))} />
            <label className="field-check" htmlFor="store-enabled">
              <input id="store-enabled" type="checkbox" checked={storeForm.enabled}
                onChange={(e) => setStoreForm((s) => ({ ...s, enabled: e.target.checked }))} />
              <span>启用远程商店来源（关闭时仅使用本地插件目录）</span>
            </label>
            <div className="modal-actions">
              <button className="btn btn-ghost" type="button" onClick={() => setStoreModal(false)}>取消</button>
              <button className="btn btn-primary" type="submit" disabled={saving}>{saving ? "保存中…" : "保存"}</button>
            </div>
          </form>
        </Modal>
      ) : null}

      {updatesModal ? (
        <Modal title="检查插件更新" onClose={() => setUpdatesModal(false)}>
          {updatesLoading ? <p className="lux-empty">正在检查可用更新…</p> : (
            updatable.length === 0 ? (
              <p className="lux-empty">所有插件均为最新版本（共检查 {updates.length} 项）。</p>
            ) : (
              <div className="update-list">
                {updatable.map((u) => (
                  <div className="update-row" key={u.id}>
                    <div className="update-info">
                      <strong>{u.id}</strong>
                      <small>v{u.currentVersion || "—"} → v{u.latestVersion}</small>
                    </div>
                    <button className="bz-mini-btn" type="button"
                      onClick={() => {
                        setUpdatesModal(false);
                        const target = storeItems.find((p) => p.id === u.id) || installedItems.find((p) => p.id === u.id);
                        if (target) void install(target);
                        else void endpoints.installPlugin({ id: u.id }).then(() => { toast("已更新 " + u.id); return loadAll(); }).catch((err) => handleAdminError(err, "更新插件失败"));
                      }}>安装更新</button>
                  </div>
                ))}
              </div>
            )
          )}
          <div className="modal-actions">
            <button className="btn btn-secondary" type="button" onClick={() => setUpdatesModal(false)}>关闭</button>
          </div>
        </Modal>
      ) : null}

      {configPlugin ? (
        <Modal title={"配置插件 · " + configPlugin.name} onClose={() => setConfigPlugin(null)} wide>
          <form className="modal-form" onSubmit={(e) => void saveConfig(e)}>
            {(configPlugin.configFields || []).length === 0 ? <p className="lux-empty">该插件无需配置参数。</p> : null}
            {(configPlugin.configFields || []).map((f) => {
              const id = "cfg-" + configPlugin.id + "-" + f.key;
              const value = configValues[f.key];
              if (f.type === "checkbox") {
                return (
                  <label className="field-check" htmlFor={id} key={f.key}>
                    <input id={id} type="checkbox" checked={Boolean(value)} onChange={(e) => setConfigValue(f.key, e.target.checked)} />
                    <span>{f.label}{f.required ? " *" : ""}</span>
                  </label>
                );
              }
              if (f.type === "select") {
                return (
                  <label htmlFor={id} key={f.key}>
                    <span>{f.label}{f.required ? " *" : ""}</span>
                    <select id={id} className="bz-select" value={String(value ?? "")}
                      onChange={(e) => setConfigValue(f.key, e.target.value)}>
                      <option value="">请选择</option>
                      {optionsOf(f).map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
                    </select>
                  </label>
                );
              }
              return (
                <label htmlFor={id} key={f.key}>
                  <span>{f.label}{f.required ? " *" : ""}</span>
                  <input id={id} className="bz-input"
                    type={f.type === "password" || f.sensitive ? "password" : f.type === "number" ? "number" : "text"}
                    value={value === undefined || value === null ? "" : String(value)}
                    onChange={(e) => setConfigValue(f.key, e.target.value)} />
                  {f.sensitive ? <small className="field-hint">留空表示保持当前密语不变</small> : null}
                </label>
              );
            })}
            <div className="modal-actions">
              <button className="btn btn-ghost" type="button" onClick={() => setConfigPlugin(null)}>取消</button>
              <button className="btn btn-primary" type="submit" disabled={saving}>{saving ? "保存中…" : "保存配置"}</button>
            </div>
          </form>
        </Modal>
      ) : null}

      {diag ? (
        <Modal title={"插件诊断 · " + diag.plugin.name} onClose={() => setDiag(null)} wide>
          <div className="diag-bar">
            <button className="bz-mini-btn" type="button" disabled={diag.checking || diag.logsLoading}
              onClick={() => void openDiagnostics(diag.plugin)}><IRefresh width={13} height={13} />重新检查</button>
          </div>
          {diag.checking ? <p className="lux-empty">正在执行健康检查…</p> : diag.health ? (
            <div className="diag-result">
              <span className={"bz-badge " + (diag.health.ok ? "ok" : "danger")}>{diag.health.ok ? "健康" : "异常"}</span>
              <span>{diag.health.message || (diag.health.ok ? "运行正常" : "检查未通过")}</span>
              {diag.health.latencyMs !== undefined ? <small>{diag.health.latencyMs} ms</small> : null}
            </div>
          ) : null}
          <h3 className="diag-subtitle">最近日志（最多 100 行）</h3>
          {diag.logsLoading ? <p className="lux-empty">正在读取日志…</p> : (
            diag.logsError ? <p className="lux-empty">{diag.logsError}</p> : (
              diag.logs && diag.logs.length > 0 ? <pre className="log-pre">{diag.logs.join("\n")}</pre> : <p className="lux-empty">暂无日志输出。</p>
            )
          )}
          <div className="modal-actions">
            <button className="btn btn-secondary" type="button" onClick={() => setDiag(null)}>关闭</button>
          </div>
        </Modal>
      ) : null}
    </div>
  );
}
