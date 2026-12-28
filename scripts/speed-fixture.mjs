import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, unlink, rmdir } from 'node:fs/promises';
import { join } from 'node:path';
import { createServer } from 'node:https';

export async function createFixture(parent) {
  const dir=await mkdtemp(join(parent,'tls-fixture-'));
  const key=join(dir,'key.pem'),cert=join(dir,'cert.pem');
  const openssl=process.env.NETSENSE_OPENSSL||'C:\\Program Files\\Git\\usr\\bin\\openssl.exe';
  async function clean(){for(const p of [key,cert])await unlink(p).catch(()=>{});await rmdir(dir).catch(()=>{});}
  try {
    execFileSync(openssl,['req','-x509','-newkey','rsa:2048','-nodes','-days','1','-keyout',key,'-out',cert,
      '-subj','/CN=localhost','-addext','subjectAltName=DNS:localhost,IP:127.0.0.1',
      '-addext','basicConstraints=critical,CA:TRUE'],{windowsHide:true,stdio:'ignore'});
    const server=createServer({key:await readFile(key),cert:await readFile(cert)},(req,res)=>{
      if(req.method==='GET'&&req.url==='/download') {
        res.writeHead(200,{'Content-Type':'application/octet-stream','Content-Length':1048576});
        let count=0;
        const timer=setInterval(()=>{res.write(Buffer.alloc(16384));if(++count===64){clearInterval(timer);res.end();}},70);
        res.on('close',()=>clearInterval(timer));
      } else if(req.method==='POST'&&req.url==='/upload') {
        let bytes=0;req.on('data',b=>{bytes+=b.length;});req.on('end',()=>{res.writeHead(bytes===1000000?200:400);res.end('ok');});
      } else {res.writeHead(404);res.end();}
    });
    await new Promise((r,j)=>{server.once('error',j);server.listen(0,'127.0.0.1',r);});
    const base='https://127.0.0.1:'+server.address().port;
    return {base,cert,close:async()=>{await new Promise(r=>server.close(r));await clean();}};
  } catch(e) {await clean();throw e;}
}
