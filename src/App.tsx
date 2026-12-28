import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Activity, LayoutDashboard, ChartNoAxesCombined, Gamepad2, PanelsTopLeft, Gauge, Wifi, Globe, Stethoscope, History, FileChartColumn, Settings as SettingsIcon, LifeBuoy, Pause, Play, Radio, ShieldCheck, Network, Menu } from 'lucide-react';
import { Monitor, HistoryPanel, Timeline, Reports, Preferences, Findings, Notice, ms, rate, useTask } from './Workspace';
import { Diagnostics, DnsTools, WindowsTools } from './Tools';
import { SpeedTest } from './SpeedTest';
import type { Settings, Snapshot } from './types';

const pages=[
  ['Overview',LayoutDashboard],['Live monitor',ChartNoAxesCombined],['Gaming',Gamepad2],
  ['Applications',PanelsTopLeft],['Speed test',Gauge],['Wi-Fi',Wifi],['DNS',Globe],
  ['Diagnostics',Stethoscope],['Timeline',History],['Reports',FileChartColumn],
  ['Troubleshooting',LifeBuoy],['Settings',SettingsIcon]
] as const;

function Compact({s}:{s:Snapshot}) {
  return <div className="compact-window">
    <div className="panelhead"><strong><Activity size={18}/> NetSense</strong>
      <button onClick={()=>void invoke('close_compact')}>Close</button></div>
    <div className="compact-metrics"><div><small>Endpoint</small><b>{ms(s.point.latency)}</b></div>
      <div><small>Jitter</small><b>{ms(s.stats.jitter)}</b></div>
      <div><small>Timeouts</small><b>{rate(s.stats.timeout_percent)}%</b></div></div>
    <p>{s.point.adapter||'No selected route'} · {s.paused?'Paused':'Monitoring'}</p>
    <small>Diagnostic endpoint {s.settings.target}</small>
  </div>;
}

export default function App() {
  const [page,setPage]=useState<string>('Overview');
  const [snap,setSnap]=useState<Snapshot|null>(null);
  const [error,setError]=useState('');
  const [collapsed,setCollapsed]=useState(false);
  const task=useTask();
  useEffect(()=>{
    let active=true;let inFlight=false;
    const refresh=async()=>{
      if(inFlight)return;inFlight=true;
      try {const data=await invoke<Snapshot>('snapshot');if(active){setSnap(data);setError('');}}
      catch(e){if(active)setError(String(e));}
      finally{inFlight=false;}
    };
    void refresh();const id=setInterval(()=>void refresh(),2000);
    return()=>{active=false;clearInterval(id);};
  },[]);
  function settings(value:Settings){setSnap(s=>s?{...s,settings:value}:s);}
  if(!snap)return <div className="panel"><h2>Starting NetSense</h2><Notice text={error}/></div>;
  if(getCurrentWindow().label==='compact')return <Compact s={snap}/>;
  const theme=snap.settings.theme;
  return <div className={'shell '+(collapsed?'collapsed ':'')+(theme==='light'?'light':theme==='system'?'system':'')}>
    <aside>
      <div className="brand"><div className="logo"><Activity size={25}/></div>
        <div className="brandtext"><strong>NetSense</strong><small>NETWORK INTELLIGENCE</small></div></div>
      <div className="navlabel">WORKSPACE</div>
      <nav>{pages.map(([name,Icon])=><button title={name} key={name} className={page===name?'active':''} onClick={()=>setPage(name)}><Icon size={19}/><span>{name}</span></button>)}</nav>
      <div className="sidefoot"><ShieldCheck size={16}/><span>Local data only</span></div>
    </aside>
    <main>
      <header><button className="icon" onClick={()=>setCollapsed(!collapsed)} aria-label="Toggle sidebar"><Menu size={19}/></button>
        <div className="crumb">Workspace <span>/</span> {page}</div>
        <div className="headright"><span className="live"><i/>{snap.paused?'Paused':'Monitoring'}</span>
          <button onClick={()=>void task.run('set_paused',{paused:!snap.paused})}>{snap.paused?<Play size={16}/>:<Pause size={16}/>} {snap.paused?'Resume':'Pause'}</button></div>
      </header>
      <section>
        <div className="eyebrow"><Radio size={14}/> NETWORK WORKSPACE</div>
        <h1>{page}</h1><p className="sub">{page==='Overview'?'Understand your connection in real time.':page==='Gaming'?'Track endpoint latency and investigate spikes during a session.':'Inspect and manage your network diagnostics.'}</p>
        <Notice text={error||task.message||snap.storage_error||''}/>
        {(page==='Overview'||page==='Live monitor'||page==='Gaming')&&<Monitor key={page} s={snap} mode={page==='Overview'?'overview':page==='Gaming'?'gaming':'live'}/>}
        {page==='Live monitor'&&<HistoryPanel/>}
        {page==='Applications'&&<WindowsTools kind="apps"/>}
        {page==='Speed test'&&<SpeedTest metered={snap.settings.metered_mode}/>}
        {page==='Wi-Fi'&&<WindowsTools kind="wifi"/>}
        {page==='DNS'&&<DnsTools s={snap}/>}
        {page==='Diagnostics'&&<Diagnostics s={snap}/>}
        {page==='Timeline'&&<Timeline/>}
        {page==='Reports'&&<Reports/>}
        {page==='Troubleshooting'&&<><Findings items={snap.findings}/><div className="panel"><h2>Investigate a connection</h2><p>Review the evidence and run the staged checks to narrow down possible causes.</p><button onClick={()=>setPage('Diagnostics')}>Open diagnostics</button></div></>}
        {page==='Settings'&&<Preferences s={snap} onSettings={settings}/>}
        <footer><Network size={14}/> NetSense 1.0.0 <span>·</span> Measurements stay on this device</footer>
      </section>
    </main>
  </div>;
}
