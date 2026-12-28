export type Point = { time: number; down: number | null; up: number | null; latency: number | null; adapter: string; received: number; sent: number; status: string };
export function percentile(values: number[], p: number): number | null { if (!values.length) return null; const s=[...values].sort((a,b)=>a-b); return s[Math.max(0,Math.min(s.length-1,Math.ceil(p*s.length)-1))]; }
export function formatRate(n: number | null | undefined) { return n == null ? '—' : n.toFixed(2); }
export function volume(n: number) { return (n/1_000_000).toFixed(2)+' MB'; }
