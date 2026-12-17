import { useId, useState } from "react";

export function Help({ label, children }: { label: string; children: React.ReactNode }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  return <span className="help-wrap" onMouseLeave={() => setOpen(false)}>
    <button type="button" className="help-dot" aria-label={label} aria-describedby={id}
      onClick={() => setOpen(value => !value)} onBlur={() => setOpen(false)}
      onKeyDown={event => { if (event.key === "Escape") setOpen(false); }}>?</button>
    <span id={id} role="tooltip" className={open ? "help-tip help-tip-open" : "help-tip"}>{children}</span>
  </span>;
}
