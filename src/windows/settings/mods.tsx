// Раздел «Моды»: свои JavaScript-моды ShellPlus и связка с Windhawk.
import { useEffect, useState } from "react";
import { L } from "../../components/Icon";
import { SettingRow, Toggle, toast } from "../../components/ui";
import { inTauri } from "../../lib/ipc";
import {
  MOD_PERMISSION_NAMES,
  MOD_TARGET_NAMES,
  MOD_TARGETS,
  mods,
  windhawk,
  type ModInfo,
  type ModTarget,
  type WindhawkMod,
  type WindhawkStatus,
} from "../../lib/mods";
import { Head } from "./sections";

export function ModsSettings() {
  return (
    <div>
      <Head title="Моды" sub="Небольшие дополнения для ShellPlus. Плюс список модов Windhawk, если он установлен." />
      <OwnMods />
      <WindhawkBlock />
    </div>
  );
}

// ---- Свои моды ShellPlus ----

function OwnMods() {
  const [list, setList] = useState<ModInfo[]>([]);
  const [edit, setEdit] = useState<{ id: string; source: string; fresh?: boolean } | null>(null);

  const reload = () => mods.list().then(setList).catch(() => {});
  useEffect(() => {
    reload();
  }, []);

  const create = async (target: ModTarget) => {
    try {
      const info = await mods.create(target);
      await reload();
      const full = await mods.get(info.id);
      setEdit({ id: info.id, source: full.source, fresh: true });
    } catch (e) {
      toast(String(e), "err");
    }
  };

  const openEditor = async (id: string) => {
    try {
      const full = await mods.get(id);
      setEdit({ id, source: full.source });
    } catch (e) {
      toast(String(e), "err");
    }
  };

  const toggle = async (m: ModInfo, on: boolean) => {
    if (on && !m.valid) {
      toast("Сначала исправь мод: " + m.problem, "err");
      return;
    }
    await mods.setEnabled(m.id, on).catch((e) => toast(String(e), "err"));
    reload();
  };

  const remove = async (m: ModInfo) => {
    if (!confirm(`Удалить мод «${m.name}»?`)) return;
    await mods.remove(m.id).catch((e) => toast(String(e), "err"));
    reload();
  };

  return (
    <>
      <div className="mods-note">
        Мод меняет только сам ShellPlus: остров, док, виджеты и обои. В Проводник, «Пуск» и другие программы Windows он не лезет.
        Код мода работает внутри ShellPlus, поэтому включай только то, что написал сам или кому доверяешь.
      </div>

      <div className="mods-create">
        <span>Создать мод для:</span>
        {MOD_TARGETS.map((t) => (
          <button key={t} className="btn small" onClick={() => create(t)} disabled={!inTauri}>
            {MOD_TARGET_NAMES[t]}
          </button>
        ))}
        <button className="btn small ghost" onClick={() => mods.openDir().catch(() => {})} disabled={!inTauri}>
          Папка модов
        </button>
      </div>

      {list.length === 0 && <div className="mods-empty">Пока ни одного своего мода. Нажми «Остров», «Док», «Виджеты» или «Обои», чтобы начать с шаблона.</div>}

      <div className="mods-list">
        {list.map((m) => (
          <div className={"mod-card" + (m.valid ? "" : " bad")} key={m.id}>
            <div className="mod-head">
              <div className="mod-name">{m.name}</div>
              <div className="mod-meta">
                {MOD_TARGET_NAMES[m.target as ModTarget] ?? m.target}
                {m.version ? ` · ${m.version}` : ""}
                {m.author ? ` · ${m.author}` : ""}
              </div>
            </div>
            {m.description && <div className="mod-desc">{m.description}</div>}
            {!m.valid && <div className="mod-problem">Не готов: {m.problem}</div>}
            {m.permissions.length > 0 && (
              <div className="mod-perms">Доступ: {m.permissions.map((p) => MOD_PERMISSION_NAMES[p] ?? p).join(", ")}</div>
            )}
            <div className="mod-actions">
              <button className="btn tiny" onClick={() => openEditor(m.id)}>
                <L name="Pencil" size={13} /> Код
              </button>
              <button className="btn tiny danger" onClick={() => remove(m)}>
                <L name="Trash2" size={13} /> Удалить
              </button>
              <div className="spacer" />
              <Toggle on={m.enabled} onChange={(v) => toggle(m, v)} />
            </div>
          </div>
        ))}
      </div>

      {edit && (
        <ModEditor
          id={edit.id}
          initial={edit.source}
          onClose={() => {
            setEdit(null);
            reload();
          }}
        />
      )}
    </>
  );
}

function ModEditor({ id, initial, onClose }: { id: string; initial: string; onClose: () => void }) {
  const [source, setSource] = useState(initial);
  const [saving, setSaving] = useState(false);

  const save = async () => {
    setSaving(true);
    try {
      const info = await mods.save(id, source);
      if (!info.valid) toast("Сохранил, но мод не готов: " + info.problem, "err");
      else toast("Сохранено. Если мод включён, изменения уже видны.");
    } catch (e) {
      toast(String(e), "err");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="mod-editor-overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="mod-editor">
        <div className="mod-editor-top">
          <span>Код мода</span>
          <div className="spacer" />
          <button className="btn small" onClick={save} disabled={saving}>
            {saving ? "Сохраняю…" : "Сохранить"}
          </button>
          <button className="btn small ghost" onClick={onClose}>
            Закрыть
          </button>
        </div>
        <textarea
          className="mod-code"
          spellCheck={false}
          value={source}
          onChange={(e) => setSource(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Tab") {
              e.preventDefault();
              const t = e.currentTarget;
              const s = t.selectionStart;
              const next = source.slice(0, s) + "  " + source.slice(t.selectionEnd);
              setSource(next);
              requestAnimationFrame(() => (t.selectionStart = t.selectionEnd = s + 2));
            }
            if ((e.ctrlKey || e.metaKey) && e.key === "s") {
              e.preventDefault();
              save();
            }
          }}
        />
        <div className="mod-editor-hint">Ctrl+S — сохранить. Моду доступен объект shellplus (см. комментарии в шаблоне).</div>
      </div>
    </div>
  );
}

// ---- Windhawk ----

function WindhawkBlock() {
  const [st, setSt] = useState<WindhawkStatus | null>(null);
  const [whMods, setWhMods] = useState<WindhawkMod[]>([]);

  const reload = () => {
    windhawk.status().then((s) => {
      setSt(s);
      if (s.installed) windhawk.mods().then(setWhMods).catch(() => {});
    }).catch(() => {});
  };
  useEffect(() => {
    reload();
  }, []);

  return (
    <div className="wh-block">
      <div className="section-title" style={{ marginTop: 18 }}>Windhawk</div>
      <div className="section-sub">
        Windhawk это отдельная бесплатная программа с открытым кодом, которая умеет менять саму Windows (Проводник, «Пуск», панель задач).
        ShellPlus её не встраивает: он только показывает её моды, а включаются они в самом Windhawk.
      </div>

      {!st?.installed ? (
        <SettingRow title="Windhawk не найден" desc="Поставь его с сайта, и здесь появится список его модов.">
          <button className="btn" onClick={() => windhawk.site().catch(() => {})} disabled={!inTauri}>
            Открыть сайт Windhawk
          </button>
        </SettingRow>
      ) : (
        <>
          <SettingRow title="Windhawk установлен" desc={st.running ? "Сейчас запущен." : "Сейчас не запущен."}>
            <button className="btn" onClick={() => windhawk.open().catch(() => toast("Не вышло открыть Windhawk", "err"))}>
              Открыть Windhawk
            </button>
          </SettingRow>
          <div className="mods-list">
            {whMods.length === 0 && <div className="mods-empty">Моды Windhawk не найдены.</div>}
            {whMods.map((m) => (
              <div className="mod-card" key={m.id}>
                <div className="mod-head">
                  <div className="mod-name">{m.name}</div>
                  <div className="mod-meta">
                    {m.enabled === null ? "в Windhawk" : m.enabled ? "включён" : "выключен"}
                    {m.version ? ` · ${m.version}` : ""}
                    {m.author ? ` · ${m.author}` : ""}
                  </div>
                </div>
                {m.description && <div className="mod-desc">{m.description}</div>}
              </div>
            ))}
          </div>
          {whMods.length > 0 && (
            <div className="mods-note subtle">
              Включать и выключать эти моды нужно в самом Windhawk: там это делается безопасно. Нажми «Открыть Windhawk».
            </div>
          )}
        </>
      )}
    </div>
  );
}
