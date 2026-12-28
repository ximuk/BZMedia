import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { formatDate } from "../../api";
import { endpoints } from "../../endpoints";
import { ICheck, IClose, IEdit, IPlus, IRefresh, ISearch, ITrash } from "../../icons";
import {
  NOTIFICATION_EVENTS,
  type NotificationDelivery,
  type NotificationDestination,
  type NotificationDestinationInput,
  type NotificationProviderDto,
} from "../../types";
import { handleAdminError, toast } from "./AdminLayout";

const EVENT_LABEL: Record<string, string> = {
  MEDIA_ADDED: "媒体新增",
  MEDIA_REMOVED: "媒体移除",
  METADATA_UPDATED: "元数据更新",
  SCAN_COMPLETED: "扫描完成",
  SCAN_FAILED: "扫描失败",
  JOB_FAILED: "作业失败",
  PLAYBACK_STARTED: "播放开始",
  PLAYBACK_STOPPED: "播放停止",
};

function eventLabel(event: string): string {
  return EVENT_LABEL[event] || event;
}

function formatAt(v?: number | string): string {
  if (v === undefined || v === null || v === "") return "—";
  if (typeof v === "number") return formatDate(v);
  const d = new Date(v);
  return Number.isNaN(d.getTime()) ? v : formatDate(d.getTime());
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

export default function NotificationsView() {
  const [tab, setTab] = useState<"destinations" | "deliveries">("destinations");
  const [destinations, setDestinations] = useState<NotificationDestination[]>([]);
  const [deliveries, setDeliveries] = useState<NotificationDelivery[]>([]);
  const [deliveriesTotal, setDeliveriesTotal] = useState(0);
  const [providers, setProviders] = useState<NotificationProviderDto[]>([]);

  const [statusFilter, setStatusFilter] = useState<"" | "enabled" | "disabled">("");
  const [search, setSearch] = useState("");
  const [deliveryStatus, setDeliveryStatus] = useState<"" | "ok" | "failed">("");
  const [deliverySearch, setDeliverySearch] = useState("");

  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState("");
  const [saving, setSaving] = useState(false);
  const [form, setForm] = useState<NotificationDestinationInput | null>(null);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [secretResult, setSecretResult] = useState<{ name: string; secret: string } | null>(null);

  async function loadAll() {
    setLoading(true);
    const [destRes, delRes, provRes] = await Promise.allSettled([
      endpoints.notificationDestinations(),
      endpoints.notificationDeliveries({ page: 1, pageSize: 200 }),
      endpoints.notificationProviders(),
    ]);
    if (destRes.status === "fulfilled") setDestinations(destRes.value.items || []);
    else handleAdminError(destRes.reason, "无法加载通知目标");
    if (delRes.status === "fulfilled") {
      setDeliveries(delRes.value.items || []);
      setDeliveriesTotal(delRes.value.total || 0);
    } else handleAdminError(delRes.reason, "无法加载投递记录");
    if (provRes.status === "fulfilled") setProviders(provRes.value.items || []);
    else handleAdminError(provRes.reason, "无法加载通知器列表");
    setLoading(false);
  }

  useEffect(() => { void loadAll(); }, []);

  function openCreate() {
    setEditingId(null);
    setForm({
      name: "",
      provider: "builtin.webhook",
      url: "",
      secret: "",
      events: ["SCAN_COMPLETED", "SCAN_FAILED", "JOB_FAILED"],
      enabled: true,
    });
  }

  function openEdit(d: NotificationDestination) {
    setEditingId(d.id);
    setForm({
      name: d.name,
      provider: d.provider,
      url: d.url || "",
      secret: "",
      events: d.events || [],
      enabled: d.enabled,
    });
  }

  function toggleEvent(event: string) {
    setForm((prev) => {
      if (!prev) return prev;
      const has = prev.events.includes(event);
      return { ...prev, events: has ? prev.events.filter((e) => e !== event) : [...prev.events, event] };
    });
  }

  async function saveDestination(e: FormEvent) {
    e.preventDefault();
    if (!form) return;
    const name = form.name.trim();
    if (!name) { toast("请填写通知名称"); return; }
    if (form.events.length === 0) { toast("请至少选择一个订阅事件"); return; }
    if (form.provider === "builtin.webhook" && !(form.url || "").trim()) { toast("请填写 Webhook URL"); return; }
    const payload: Partial<NotificationDestinationInput> = {
      name,
      provider: form.provider,
      url: (form.url || "").trim() || undefined,
      events: form.events,
      enabled: Boolean(form.enabled),
    };
    if ((form.secret || "").trim()) payload.secret = (form.secret || "").trim();
    setSaving(true);
    try {
      if (editingId) await endpoints.patchNotificationDestination(editingId, payload);
      else await endpoints.createNotificationDestination(payload as NotificationDestinationInput);
      toast(editingId ? "通知目标已更新" : "通知目标已创建");
      setForm(null);
      await loadAll();
    } catch (err) {
      handleAdminError(err, "保存通知目标失败");
    } finally {
      setSaving(false);
    }
  }

  async function testDestination(d: NotificationDestination) {
    setBusyId(d.id);
    try {
      const res = await endpoints.testNotificationDestination(d.id);
      toast((res.ok ? "测试发送成功：" : "测试发送失败：") + (res.message || "无详细信息"));
      await loadAll();
    } catch (e) {
      handleAdminError(e, "测试通知失败");
    } finally {
      setBusyId("");
    }
  }

  async function rotateSecret(d: NotificationDestination) {
    setBusyId(d.id);
    try {
      const res = await endpoints.rotateNotificationSecret(d.id);
      setSecretResult({ name: d.name, secret: res.secret });
      toast("已轮换「" + d.name + "」的密语");
      await loadAll();
    } catch (e) {
      handleAdminError(e, "轮换密语失败");
    } finally {
      setBusyId("");
    }
  }

  async function removeDestination(d: NotificationDestination) {
    if (!window.confirm("确定删除通知目标「" + d.name + "」吗？")) return;
    setBusyId(d.id);
    try {
      await endpoints.deleteNotificationDestination(d.id);
      toast("已删除通知目标「" + d.name + "」");
      await loadAll();
    } catch (e) {
      handleAdminError(e, "删除通知目标失败");
    } finally {
      setBusyId("");
    }
  }

  async function retryDelivery(del: NotificationDelivery) {
    setBusyId(del.id);
    try {
      const res = await endpoints.retryNotificationDelivery(del.id);
      toast(res.delivery.status === "ok" ? "重试投递成功" : "重试投递失败：" + (res.delivery.message || "请查看投递记录"));
      await loadAll();
    } catch (e) {
      handleAdminError(e, "重试投递失败");
    } finally {
      setBusyId("");
    }
  }

  const providerOptions: { id: string; label: string }[] = [
    { id: "builtin.webhook", label: "内置 Webhook（builtin.webhook）" },
    ...providers
      .filter((p) => p.id !== "builtin.webhook")
      .map((p) => ({ id: p.id, label: (p.name || p.id) + "（" + p.id + "）" })),
  ];
  if (form && !providerOptions.some((o) => o.id === form.provider)) {
    providerOptions.push({ id: form.provider, label: form.provider });
  }

  const filteredDestinations = destinations.filter((d) => {
    if (statusFilter === "enabled" && !d.enabled) return false;
    if (statusFilter === "disabled" && d.enabled) return false;
    if (!search.trim()) return true;
    const needle = search.trim().toLowerCase();
    return (d.name || "").toLowerCase().includes(needle)
      || (d.provider || "").toLowerCase().includes(needle)
      || (d.events || []).some((eve) => eve.toLowerCase().includes(needle));
  });

  const filteredDeliveries = deliveries.filter((d) => {
    if (deliveryStatus && d.status !== deliveryStatus) return false;
    if (!deliverySearch.trim()) return true;
    const needle = deliverySearch.trim().toLowerCase();
    return (d.destinationName || "").toLowerCase().includes(needle)
      || (d.event || "").toLowerCase().includes(needle)
      || (d.message || "").toLowerCase().includes(needle);
  });

  const activeChannels = destinations.filter((d) => d.enabled).length;
  const activeProviders = providers.filter((p) => p.enabled).length;

  return (
    <div className="admin-notifications">
      <div className="page-head admin-page-head">
        <div className="admin-head-title">
          <span className="eyebrow">BZMEDIA / NOTIFICATIONS</span>
          <h1>通知</h1>
        </div>
        <div className="admin-head-actions">
          <button className="btn btn-primary" type="button" onClick={openCreate}><IPlus width={16} height={16} />新建通知</button>
        </div>
      </div>

      <div className="admin-body">
        <div className="notif-overview" aria-label="通知概览">
          <div className="notif-stat surface">
            <span>已配置通知</span>
            <strong>{destinations.length}</strong>
            <small>已创建的通知目标</small>
          </div>
          <div className="notif-stat surface">
            <span>运行中渠道</span>
            <strong>{activeChannels}</strong>
            <small>当前已启用的目标</small>
          </div>
          <div className="notif-stat surface">
            <span>可用通知器</span>
            <strong>{activeProviders}</strong>
            <small>共 {providers.length} 个已注册通知器</small>
          </div>
        </div>

        <div className="admin-pill-tabs" role="tablist" aria-label="通知视图">
          <button type="button" role="tab" aria-current={tab === "destinations" ? "true" : undefined}
            className={"chip" + (tab === "destinations" ? " active" : "")} onClick={() => setTab("destinations")}>
            通知目标 {destinations.length}
          </button>
          <button type="button" role="tab" aria-current={tab === "deliveries" ? "true" : undefined}
            className={"chip" + (tab === "deliveries" ? " active" : "")} onClick={() => setTab("deliveries")}>
            投递记录 {deliveriesTotal}
          </button>
        </div>

        {tab === "destinations" ? (
          <>
            <div className="admin-filter-bar">
              <div className="admin-pill-tabs compact" role="group" aria-label="状态筛选">
                {([["", "全部"], ["enabled", "已启用"], ["disabled", "已停用"]] as const).map(([val, label]) => (
                  <button key={val} type="button" className={"chip" + (statusFilter === val ? " active" : "")}
                    aria-current={statusFilter === val ? "true" : undefined} onClick={() => setStatusFilter(val)}>{label}</button>
                ))}
              </div>
              <div className="admin-search">
                <ISearch width={16} height={16} />
                <input className="bz-input" type="search" placeholder="搜索名称、Provider 或事件" aria-label="搜索通知目标"
                  value={search} onChange={(e) => setSearch(e.target.value)} />
              </div>
            </div>

            {loading && destinations.length === 0 ? <div className="state-box"><p>正在加载通知目标…</p></div> : null}
            {!loading && filteredDestinations.length === 0 ? (
              <div className="state-box" role="status">
                <h3>暂无符合条件的通知目标</h3>
                <p>新建通知目标后，可将扫描、作业与播放事件推送至内置 Webhook 或插件通知器。</p>
                <div className="state-actions"><button className="btn btn-primary" type="button" onClick={openCreate}>新建通知</button></div>
              </div>
            ) : null}

            {filteredDestinations.length > 0 ? (
              <div className="notif-list">
                {filteredDestinations.map((d) => (
                  <article className="notif-card surface" key={d.id}>
                    <div className="notif-card-head">
                      <div className="notif-title-row">
                        <h3 title={d.name}>{d.name}</h3>
                        <span className={"bz-badge " + (d.enabled ? "ok" : "muted")}>{d.enabled ? "已启用" : "已停用"}</span>
                        {d.lastStatus ? <span className={"bz-badge " + (d.lastStatus === "failed" ? "danger" : "ok")}>最近：{d.lastStatus}</span> : null}
                      </div>
                      <span className="bz-badge muted">{d.provider}</span>
                    </div>
                    {d.url ? <p className="notif-url" title={d.url}>{d.url}</p> : null}
                    <div className="notif-events">
                      {(d.events || []).map((eve) => <span className="plugin-tag" key={eve}>{eventLabel(eve)}</span>)}
                    </div>
                    <div className="notif-meta">
                      <span>创建：{formatAt(d.createdAt)}</span>
                      {d.secret ? <span>已设置密语</span> : <span>未设置密语</span>}
                    </div>
                    <div className="notif-actions">
                      <button className="bz-mini-btn" type="button" onClick={() => openEdit(d)}><IEdit width={13} height={13} />编辑</button>
                      <button className="bz-mini-btn" type="button" disabled={busyId === d.id} onClick={() => void testDestination(d)}><ICheck width={13} height={13} />测试</button>
                      <button className="bz-mini-btn" type="button" disabled={busyId === d.id} onClick={() => void rotateSecret(d)}>轮换密语</button>
                      <button className="bz-mini-btn danger" type="button" disabled={busyId === d.id} onClick={() => void removeDestination(d)}><ITrash width={13} height={13} />删除</button>
                    </div>
                  </article>
                ))}
              </div>
            ) : null}
          </>
        ) : (
          <>
            <div className="admin-filter-bar">
              <div className="admin-pill-tabs compact" role="group" aria-label="投递状态筛选">
                {([["", "全部"], ["ok", "成功"], ["failed", "失败"]] as const).map(([val, label]) => (
                  <button key={val} type="button" className={"chip" + (deliveryStatus === val ? " active" : "")}
                    aria-current={deliveryStatus === val ? "true" : undefined} onClick={() => setDeliveryStatus(val)}>{label}</button>
                ))}
              </div>
              <div className="admin-search">
                <ISearch width={16} height={16} />
                <input className="bz-input" type="search" placeholder="搜索目标、事件或说明" aria-label="搜索投递记录"
                  value={deliverySearch} onChange={(e) => setDeliverySearch(e.target.value)} />
              </div>
              <button className="bz-mini-btn" type="button" onClick={() => void loadAll()}><IRefresh width={13} height={13} />刷新</button>
            </div>

            <section className="surface panel" aria-labelledby="deliveries-title">
              <h2 id="deliveries-title">投递记录<small>最近 {deliveries.length} / {deliveriesTotal} 条</small></h2>
              {filteredDeliveries.length === 0 ? (
                <p className="lux-empty">{loading ? "正在加载投递记录…" : "暂无符合条件的投递记录。"}</p>
              ) : (
                <div className="bz-table-wrap">
                  <table className="bz-table">
                    <thead><tr><th>时间</th><th>目标</th><th>事件</th><th>状态</th><th>说明</th><th>操作</th></tr></thead>
                    <tbody>
                      {filteredDeliveries.map((del) => (
                        <tr key={del.id}>
                          <td>{formatAt(del.at)}</td>
                          <td>{del.destinationName}</td>
                          <td>{eventLabel(del.event)}</td>
                          <td><span className={"bz-badge " + (del.status === "ok" ? "ok" : "danger")}>{del.status === "ok" ? "成功" : "失败"}</span></td>
                          <td className="delivery-message" title={del.message}>{del.message || "—"}</td>
                          <td>
                            {del.status === "failed" ? (
                              <button className="bz-mini-btn" type="button" disabled={busyId === del.id} onClick={() => void retryDelivery(del)}>重试</button>
                            ) : "—"}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </section>
          </>
        )}
      </div>

      {form ? (
        <Modal title={editingId ? "编辑通知目标" : "新建通知目标"} onClose={() => setForm(null)} wide>
          <form className="modal-form" onSubmit={(e) => void saveDestination(e)}>
            <label htmlFor="notif-name">名称 <span className="required-mark">*</span></label>
            <input id="notif-name" className="bz-input" type="text" placeholder="例如：服务器告警群"
              value={form.name} onChange={(e) => setForm((f) => f ? { ...f, name: e.target.value } : f)} />

            <label htmlFor="notif-provider">通知 Provider <span className="required-mark">*</span></label>
            <select id="notif-provider" className="bz-select" value={form.provider}
              onChange={(e) => setForm((f) => f ? { ...f, provider: e.target.value } : f)}>
              {providerOptions.map((p) => <option key={p.id} value={p.id}>{p.label}</option>)}
            </select>

            <label htmlFor="notif-url">Webhook URL</label>
            <input id="notif-url" className="bz-input" type="text" placeholder="https://..."
              value={form.url} onChange={(e) => setForm((f) => f ? { ...f, url: e.target.value } : f)} />

            <label htmlFor="notif-secret">密语（Secret）</label>
            <input id="notif-secret" className="bz-input" type="password"
              placeholder={editingId ? "留空表示保持当前密语" : "可选，发送时置于 X-BZMedia-Token 头"}
              value={form.secret} onChange={(e) => setForm((f) => f ? { ...f, secret: e.target.value } : f)} />

            <div className="field-group">
              <span className="field-group-label">订阅事件 <span className="required-mark">*</span></span>
              <div className="check-grid">
                {NOTIFICATION_EVENTS.map((eve) => (
                  <label className="check-item" key={eve}>
                    <input type="checkbox" checked={form.events.includes(eve)} onChange={() => toggleEvent(eve)} />
                    <span>{eventLabel(eve)}</span>
                  </label>
                ))}
              </div>
            </div>

            <label className="field-check" htmlFor="notif-enabled">
              <input id="notif-enabled" type="checkbox" checked={Boolean(form.enabled)}
                onChange={(e) => setForm((f) => f ? { ...f, enabled: e.target.checked } : f)} />
              <span>启用此通知目标</span>
            </label>

            <div className="modal-actions">
              <button className="btn btn-ghost" type="button" onClick={() => setForm(null)}>取消</button>
              <button className="btn btn-primary" type="submit" disabled={saving}>{saving ? "保存中…" : "保存"}</button>
            </div>
          </form>
        </Modal>
      ) : null}

      {secretResult ? (
        <Modal title="新密语已生成" onClose={() => setSecretResult(null)}>
          <p className="lux-empty">目标「{secretResult.name}」的新密语如下，请妥善保存：</p>
          <code className="secret-code">{secretResult.secret}</code>
          <div className="modal-actions">
            <button className="btn btn-primary" type="button" onClick={() => setSecretResult(null)}>完成</button>
          </div>
        </Modal>
      ) : null}
    </div>
  );
}
