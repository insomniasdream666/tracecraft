import React from "react";
import { usePCBStore } from "../../stores/pcbStore";

/** Chooses the net that new manual traces are assigned to. */
export function RouteNetPicker() {
  const { board, activeNetId, setActiveNetId } = usePCBStore();
  const nets = board?.netlist.nets ?? [];

  return (
    <label className="flex items-center gap-1 px-2 py-1 text-xs bg-bg-surface border border-border rounded text-text">
      <span className="text-text-muted">Net</span>
      <select
        aria-label="Trace net"
        value={activeNetId == null ? "" : String(activeNetId)}
        onChange={(e) => setActiveNetId(e.target.value === "" ? null : Number(e.target.value))}
        className="bg-bg-deep text-text rounded px-1 py-0.5 max-w-[160px]"
      >
        <option value="">(none)</option>
        {nets.map((n) => (
          <option key={n.id} value={String(n.id)}>{n.name}</option>
        ))}
      </select>
    </label>
  );
}
