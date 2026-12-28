export type Settings = {
  target:string; interval:number; adapter:string; external:boolean; threshold:number;
  background:boolean; retention:number; theme:string; notifications:boolean;
  quiet_during_sessions:boolean; cooldown_seconds:number; data_limit_mb:number|null; max_db_mb:number; wifi_monitor:boolean;
  metered_mode:boolean; bandwidth_threshold_mbps:number|null;
};
export type Adapter = {
  name:string; index:number; kind:string; up:boolean; link_mbps:number|null;
  addresses:string[]; dns:string[]; gateways:string[]; default_route:boolean; received:number; sent:number;
};
export type Point = {
  time:number; down:number|null; up:number|null; latency:number|null; gateway_latency:number|null;
  target:string; probe_attempted:boolean; wifi_signal:number|null; adapter:string; status:string; adapters:Adapter[];
};
export type Stats = {
  attempts:number; successes:number; timeout_percent:number|null; min:number|null; max:number|null;
  mean:number|null; median:number|null; p95:number|null; jitter:number|null; peak_down:number|null; peak_up:number|null;
};
export type Finding = {symptom:string; evidence:string; possibility:string; action:string; limitation:string; confidence:string};
export type Snapshot = {
  point:Point; history:Point[]; events:[number,string][]; settings:Settings; paused:boolean; started:number;
  session_rx:number; session_tx:number; stats:Stats; findings:Finding[]; storage_error:string|null; active_session:number|null; active_session_started:number|null;
};
export type Bucket = {time:number;down:number|null;up:number|null;latency:number|null;rx:number;tx:number;samples:number};
export type Session = {id:number;name:string;started:number;ended:number|null;summary:Record<string,unknown>|null};
