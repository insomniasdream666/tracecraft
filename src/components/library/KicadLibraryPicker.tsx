import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import toast from "react-hot-toast";
import { Dialog } from "../common/Dialog";

interface DownloadProgress {
  phase: string;
  current: number;
  total: number;
  message: string;
}

interface KicadCatalog {
  symbols: string[];
  footprints: string[];
}

interface KicadLibraryPickerProps {
  open: boolean;
  onClose: () => void;
  onImported: () => void;
}

const CANCELLED = "Download cancelled";

export function KicadLibraryPicker({ open, onClose, onImported }: KicadLibraryPickerProps) {
  const [catalog, setCatalog] = useState<KicadCatalog | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [selectedSymbols, setSelectedSymbols] = useState<Set<string>>(new Set());
  const [selectedFootprints, setSelectedFootprints] = useState<Set<string>>(new Set());
  const [filter, setFilter] = useState("");
  const [busy, setBusy] = useState<"list" | "import" | null>(null);
  const [progress, setProgress] = useState<DownloadProgress | null>(null);

  useEffect(() => {
    if (!open) return;
    const unlisten = listen<DownloadProgress>("kicad-download-progress", (e) => setProgress(e.payload));
    return () => { unlisten.then((fn) => fn()); };
  }, [open]);

  // Reads the library list on every open. Archives are cached, so this only
  // re-downloads when the server reports a change.
  useEffect(() => {
    if (!open) return;
    setBusy("list");
    setLoadError(null);
    invoke<KicadCatalog>("list_kicad_libraries")
      .then(setCatalog)
      .catch((e) => setLoadError(String(e)))
      .finally(() => {
        setBusy(null);
        setProgress(null);
      });
  }, [open]);

  const toggle = (set: Set<string>, name: string, update: (s: Set<string>) => void) => {
    const next = new Set(set);
    if (next.has(name)) next.delete(name);
    else next.add(name);
    update(next);
  };

  const matches = (names: string[]) =>
    names.filter((n) => n.toLowerCase().includes(filter.trim().toLowerCase()));

  const setAll = (names: string[], on: boolean, current: Set<string>, update: (s: Set<string>) => void) => {
    const next = new Set(current);
    for (const n of matches(names)) {
      if (on) next.add(n);
      else next.delete(n);
    }
    update(next);
  };

  const importSelected = async () => {
    setBusy("import");
    setProgress({ phase: "start", current: 0, total: 1, message: "Starting import..." });
    try {
      const message = await invoke<string>("download_kicad_libraries", {
        symbols: [...selectedSymbols],
        footprints: [...selectedFootprints],
      });
      toast.success(message);
      onImported();
      onClose();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(null);
      setProgress(null);
    }
  };

  const stop = () => {
    invoke("cancel_kicad_download").catch(() => {});
  };

  const close = () => {
    if (!busy) onClose();
  };

  const count = selectedSymbols.size + selectedFootprints.size;
  const sectionClass = "border border-border rounded p-2 space-y-1 min-w-0";
  const buttonClass = "text-[11px] px-1.5 py-0.5 rounded bg-bg-elevated text-text-secondary hover:text-text-primary disabled:opacity-40";

  const renderSection = (
    title: string,
    names: string[],
    selected: Set<string>,
    update: (s: Set<string>) => void,
  ) => (
    <div className={sectionClass}>
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-semibold text-text-primary">
          {title} ({selected.size}/{names.length})
        </span>
        <span className="flex gap-1">
          <button className={buttonClass} disabled={!!busy} onClick={() => setAll(names, true, selected, update)}>All</button>
          <button className={buttonClass} disabled={!!busy} onClick={() => setAll(names, false, selected, update)}>None</button>
        </span>
      </div>
      <div className="max-h-48 overflow-y-auto space-y-0.5">
        {matches(names).map((name) => (
          <label key={name} className="flex items-center gap-2 text-xs text-text-secondary hover:text-text-primary cursor-pointer">
            <input
              type="checkbox"
              checked={selected.has(name)}
              disabled={!!busy}
              onChange={() => toggle(selected, name, update)}
            />
            <span className="truncate">{name}</span>
          </label>
        ))}
      </div>
    </div>
  );

  return (
    <Dialog open={open} title="Download KiCad Libraries" onClose={close}>
      <div className="space-y-3">
        <p className="text-xs text-text-muted">
          Choose the libraries to import. Downloaded archives are kept, so later imports skip
          the download when KiCad has not changed them.
        </p>

        <input
          type="search"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder="Filter libraries..."
          className="w-full px-2 py-1 text-xs bg-bg-deep border border-border rounded text-text-primary"
        />

        {busy === "list" && (
          <p className="text-xs text-text-secondary">{progress?.message ?? "Loading library list..."}</p>
        )}

        {loadError && (
          <div className="px-2 py-1 text-xs bg-red-900/80 text-red-200 rounded border border-red-700">
            {loadError === CANCELLED ? "Stopped. No libraries were loaded." : loadError}
          </div>
        )}

        {catalog && (
          <div className="grid grid-cols-2 gap-2">
            {renderSection("Symbols", catalog.symbols, selectedSymbols, setSelectedSymbols)}
            {renderSection("Footprints", catalog.footprints, selectedFootprints, setSelectedFootprints)}
          </div>
        )}

        {busy === "import" && progress && (
          <div className="space-y-1">
            <div className="h-1.5 bg-bg-deep rounded-full overflow-hidden">
              <div
                className="h-full bg-copper rounded-full transition-all duration-300"
                style={{ width: `${progress.total > 0 ? Math.min(100, (progress.current / progress.total) * 100) : 0}%` }}
              />
            </div>
            <p className="text-[10px] text-text-muted text-center truncate">{progress.message}</p>
          </div>
        )}

        <div className="flex items-center justify-between gap-2 pt-1">
          <span className="text-xs text-text-muted">{count} selected</span>
          {busy === "import" ? (
            <button onClick={stop} className="px-3 py-1.5 text-xs rounded border border-border bg-bg-elevated text-text-primary hover:bg-bg-surface">
              Stop
            </button>
          ) : (
            <button
              onClick={importSelected}
              disabled={!!busy || count === 0}
              className="px-3 py-1.5 text-xs rounded bg-copper text-bg-deep disabled:opacity-40 disabled:cursor-not-allowed"
            >
              Import selected
            </button>
          )}
        </div>
      </div>
    </Dialog>
  );
}
