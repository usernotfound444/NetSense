import { useState } from 'react';
import { Findings, Notice, Row, ms, useTask } from './Workspace';
import type { Snapshot } from './types';
type Stage={name:string;status:string;detail:string};
type Answer={resolver:string;record:string;elapsed_ms:number|null;addresses:string[];error:string|null};
type Wireless={index:number;ssid:string;signal:number;channel:number|null;receive_kbps:number;transmit_kbps:number;phy:number;authentication:number;encrypted:boolean};
type Nearby={ssid:string;frequency_mhz:number;band:string;channel:number|null;signal:number;rssi_dbm:number};
export function Diagnostics({s}:{s:Snapshot}) {
  const task=useTask();const [stages,setStages]=useState<Stage[]>([]);
  const [label,setLabel]=useState('');
  async function check(){const v=await task.run<Stage[]>('run_diagnostics');if(v)setStages(v);}
  return <>
    <div className="panel"><h2>Connection checks</h2>
      <p>Checks the selected adapter, gateway, diagnostic endpoint, DNS and HTTPS. External checks follow your probe setting.</p>
      <button disabled={task.busy} onClick={()=>void check()}>{task.busy?'Checking…':'Run diagnostics'}</button>
      <Notice text={task.message}/>
      {stages.map(x=><div className="stage" key={x.name}><strong>{x.name}</strong><span className="tag">{x.status}</span><p>{x.detail}</p></div>)}
    </div>
    <div className="panel"><h2>Hotspot and tethering</h2>
      <p>Compare gateway and endpoint latency while marking phone calls or reconnects. Windows cannot report phone call state, cellular signal or carrier internals.</p>
      <Row label="Gateway latency" value={ms(s.point.gateway_latency)}/>
      <Row label="Endpoint latency" value={ms(s.point.latency)}/>
      <div className="actions"><input value={label} onChange={e=>setLabel(e.target.value)} placeholder="Incoming call or other event"/>
        <button disabled={!label.trim()} onClick={()=>void task.run('mark',{label}).then(()=>setLabel(''))}>Mark event</button></div>
    </div>
    <Findings items={s.findings}/>
  </>;
}
export function DnsTools({s}:{s:Snapshot}) {
  const task=useTask();const [target,setTarget]=useState('example.com');
  const [resolvers,setResolvers]=useState('');const [system,setSystem]=useState('');
  const [answers,setAnswers]=useState<Answer[]>([]);
  const adapter=s.point.adapters.find(a=>a.name===s.point.adapter);
  async function resolve(){const v=await task.run<string>('dns_test',{target});if(v)setSystem(v);}
  async function compare(){const v=await task.run<Answer[]>('dns_compare',{target,resolvers:resolvers.split(',').map(x=>x.trim()).filter(Boolean)});if(v)setAnswers(v);}
  return <div className="panel"><h2>DNS resolution</h2>
    <p>Configured resolvers · {adapter?.dns.join(', ')||'Unavailable'}</p>
    <label>Hostname <input value={target} onChange={e=>setTarget(e.target.value)}/></label>
    <div className="actions"><button disabled={task.busy} onClick={()=>void resolve()}>Test Windows resolver</button></div>
    {system&&<p>{system}</p>}
    <label>Resolver IP addresses, separated by commas <input value={resolvers} onChange={e=>setResolvers(e.target.value)} placeholder="Up to three authorized resolvers"/></label>
    <div className="actions"><button disabled={task.busy||!resolvers.trim()} onClick={()=>void compare()}>Compare resolvers</button></div>
    <p>Direct UDP queries can bypass the local cache. Results may still be cached by the resolver. DNS speed usually has little effect on established game connections.</p>
    <Notice text={task.message}/>
    {answers.map((a,i)=><div className="stage" key={i}><strong>{a.resolver} · {a.record}</strong><p>{a.error||ms(a.elapsed_ms)+' · '+(a.addresses.join(', ')||'No matching records')}</p></div>)}
  </div>;
}
export function WindowsTools({kind}:{kind:'wifi'|'apps'}) {
  const task=useTask();const [output,setOutput]=useState('');
  const [wireless,setWireless]=useState<Wireless[]>([]);
  const [nearby,setNearby]=useState<Nearby[]>([]);
  async function read(k:string){
    if(k==='wifi') {const v=await task.run<Wireless[]>('wifi_status');if(v){setWireless(v);setNearby([]);setOutput('');}return;}
    if(k==='survey') {const v=await task.run<Nearby[]>('wifi_survey');if(v){setNearby(v);setWireless([]);setOutput('');}return;}
    setWireless([]);const v=await task.run<string>('windows_info',{kind:k});if(v!==undefined)setOutput(v);
  }
  return <div className="panel"><h2>{kind==='wifi'?'Wireless information':'Application connections'}</h2>
    <p>{kind==='wifi'?'Windows may require location consent to reveal wireless details. A nearby survey runs only when requested. Channel overlap alone does not establish interference.':'This view counts established TCP connections by process. Windows connection counts do not measure per-process throughput. Short-lived processes may be missed.'}</p>
    <div className="actions"><button disabled={task.busy} onClick={()=>void read(kind)}>{kind==='wifi'?'Read connection':'Refresh connections'}</button>
      {kind==='wifi'&&<button disabled={task.busy} onClick={()=>void read('survey')}>Survey nearby networks</button>}</div>
    <Notice text={task.message}/>
    {wireless.map(w=><div className="stage" key={w.index}><strong>{w.ssid||'Connected network'}</strong>
      <Row label="Signal quality" value={w.signal+'%'}/><Row label="Channel" value={w.channel??'Unavailable'}/>
      <Row label="Receive / transmit link" value={(w.receive_kbps/1000).toFixed(1)+' / '+(w.transmit_kbps/1000).toFixed(1)+' Mbps'}/>
      <Row label="PHY / authentication codes" value={w.phy+' / '+w.authentication}/>
      <Row label="Encryption" value={w.encrypted?'Enabled':'Disabled'}/>
    </div>)}
    {nearby.length>0&&<div className="stage"><h2>Channel distribution</h2>
      {Array.from(new Set(nearby.map(n=>n.band+' · '+(n.channel??'?')))).map(key=><Row key={key} label={key} value={nearby.filter(n=>n.band+' · '+(n.channel??'?')===key).length+' networks'}/>)}
      <p>Nearby observations use a 20 MHz center-frequency proximity estimate. Actual channel width and interference may differ.</p>
      {nearby.map((n,i)=><div className="row" key={i}><span>{n.ssid||'Hidden network'} · {n.band} / {n.channel??'?'}</span>
        <b>{n.signal}% · {n.rssi_dbm} dBm {nearby.some((m,j)=>j!==i&&Math.abs(m.frequency_mhz-n.frequency_mhz)<20)?'· possible overlap':''}</b></div>)}
    </div>}
    {output&&<pre>{output}</pre>}
  </div>;
}
