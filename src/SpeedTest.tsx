import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

type Result = {
  time: number; download_mbps: number; upload_mbps: number;
  idle_ms: number[]; download_ms: number[]; upload_ms: number[];
  downloaded_bytes: number; uploaded_bytes: number;
};
const mean = (a: number[]) => a.length ? a.reduce((x,y) => x+y,0)/a.length : null;
const ms = (n: number | null) => n == null ? 'Unavailable' : n.toFixed(1)+' ms';

export function SpeedTest({metered}:{metered:boolean}) {
  const [download,setDownload] = useState('');
  const [upload,setUpload] = useState('');
  const [consent,setConsent] = useState(false);
  const [phase,setPhase] = useState('');
  const [running,setRunning] = useState(false);
  const [error,setError] = useState('');
  const [results,setResults] = useState<Result[]>([]);
  useEffect(() => {
    void invoke<Result[]>('speed_history').then(setResults).catch(e=>setError(String(e)));
    void invoke<boolean>('speed_running').then(setRunning).catch(()=>{});
    const subscription = listen<string>('speed-phase', e=>setPhase(e.payload));
    const finished = listen('speed-finished',()=>{setRunning(false);void invoke<Result[]>('speed_history').then(setResults).catch(()=>{});});
    return () => { void subscription.then(unlisten=>unlisten());void finished.then(unlisten=>unlisten()); };
  }, []);
  async function start() {
    setRunning(true); setError(''); setPhase('Starting');
    try {
      await invoke<Result>('run_speed_test',{downloadUrl:download,uploadUrl:upload});
      setResults(await invoke<Result[]>('speed_history')); setPhase('Complete');
    } catch(e) { setError(String(e)); setPhase(''); }
    finally { setRunning(false); setConsent(false); }
  }
  const latest=results[0];
  const idle=latest ? mean(latest.idle_ms) : null;
  const loaded=(samples:number[]) => {
    const value=mean(samples);
    return value==null ? 'Unavailable' : ms(value)+' · '+samples.length+' samples'+
      (idle==null?'':` · ${(value-idle).toFixed(1)} ms vs idle`) +
      (samples.length>1?` · range ${Math.min(...samples).toFixed(1)}–${Math.max(...samples).toFixed(1)} ms`:'');
  };
  return <>
    <div className="panel settings">
      <h2>Authorized bandwidth test</h2>
      {metered&&<p className="notice">Metered mode blocks bandwidth tests. You can change this preference in Settings.</p>}
      <p>Provide HTTPS endpoints you are authorized to test. The download must return at most 10 MB. The upload endpoint must accept a 1 MB POST body and return at most 1 MB. Allow approximately 12 MB plus protocol overhead. Check metered or mobile data limits first.</p>
      <label>Download URL<input value={download} onChange={e=>setDownload(e.target.value)} placeholder="https://your-server/test-file"/></label>
      <label>Upload URL<input value={upload} onChange={e=>setUpload(e.target.value)} placeholder="https://your-server/upload"/></label>
      <p><label><input type="checkbox" checked={consent} onChange={e=>setConsent(e.target.checked)}/> I have permission to use these endpoints and accept the data usage.</label></p>
      <div className="actions">
        <button disabled={metered || running || !consent || !download || !upload} onClick={()=>void start()}>Start test</button>
        {running&&<button onClick={()=>void invoke('cancel_speed_test')}>Cancel</button>}
      </div>
      {phase&&<p role="status">{phase}</p>}
      {error&&<p role="alert" className="notice error">{error}</p>}
    </div>
    {latest&&<div className="panel">
      <h2>Latest result</h2>
      <p>{new Date(latest.time).toLocaleString()}</p>
      <div className="row"><span>Download</span><b>{latest.download_mbps.toFixed(2)} Mbps</b></div>
      <div className="row"><span>Upload</span><b>{latest.upload_mbps.toFixed(2)} Mbps</b></div>
      <div className="row"><span>Idle ICMP latency</span><b>{ms(idle)} · {latest.idle_ms.length} samples</b></div>
      <div className="row"><span>Download-loaded ICMP</span><b>{loaded(latest.download_ms)}</b></div>
      <div className="row"><span>Upload-loaded ICMP</span><b>{loaded(latest.upload_ms)}</b></div>
      <p>Rates include connection and server response time. Higher latency under load can indicate queueing. Endpoint and network conditions also affect results.</p>
    </div>}
    {results.length>1&&<div className="panel"><h2>Previous tests</h2>{results.slice(1).map((r,i)=><div className="row" key={i}><span>{new Date(r.time).toLocaleString()}</span><b>↓ {r.download_mbps.toFixed(2)} / ↑ {r.upload_mbps.toFixed(2)} Mbps</b></div>)}</div>}
  </>;
}
