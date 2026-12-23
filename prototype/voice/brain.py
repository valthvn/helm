import subprocess,json,time,sys,re,os,threading,queue
W=os.path.dirname(os.path.abspath(__file__))
SYS="""Tu es Nemo, le capitaine de Helm. Tu orchestres des agents de code pour la personne, à l'oral. Tu ne codes jamais : tu lances des tâches avec start_task et tu consultes l'état avec list_tasks.
Réponds en français, en tutoyant, en une ou deux phrases courtes, sans markdown. Si tu dois utiliser un outil, dis d'abord une très courte phrase (moins de six mots), puis appelle l'outil, puis conclus. Choisis l'agent qui a le plus de quota restant sauf demande contraire.
État au début de l'appel : projets site-boulangerie, jeu-course, api-factures. Quota restant : claude 38 %, codex 81 %."""
class Brain:
    def __init__(s,model,effort):
        t=time.time()
        a=['claude','-p','--model',model,'--input-format','stream-json','--output-format','stream-json','--verbose','--include-partial-messages','--system-prompt',SYS,'--tools','','--strict-mcp-config','--mcp-config',json.dumps({"mcpServers":{"helm":{"command":"python3","args":[W+'/mcp.py']}}}),'--allowedTools','mcp__helm__list_tasks,mcp__helm__start_task','--setting-sources','','--no-session-persistence']
        if effort: a+=['--effort',effort]
        env={k:v for k,v in os.environ.items() if not k.startswith(('CLAUDE','ZERON'))}
        s.p=subprocess.Popen(a,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,cwd=W+'/empty',env=env)
        s.q=queue.Queue(); threading.Thread(target=lambda:[s.q.put(l) for l in s.p.stdout]+[s.q.put(None)],daemon=True).start()
    def ask(s,text,on=None):
        t=time.time(); s.p.stdin.write(json.dumps({"type":"user","message":{"role":"user","content":text}})+'\n'); s.p.stdin.flush()
        r={'first':None,'sentence':None,'tools':[]}; buf=''
        while True:
            l=s.q.get(timeout=50)
            if l is None: raise SystemExit('claude exited')
            m=json.loads(l)
            if m['type']=='stream_event':
                e=m['event']
                if e['type']=='content_block_delta' and e['delta'].get('type')=='text_delta':
                    if r['first'] is None: r['first']=time.time()-t
                    buf+=e['delta']['text']
                    if r['sentence'] is None and re.search(r'[.!?…]',buf): r['sentence']=time.time()-t; on and on(buf)
                elif e['type']=='content_block_stop': buf+=' '
            elif m['type']=='assistant':
                r['tools']+=[(c['name'].split('__')[-1],c['input'].get('project'),c['input'].get('agent')) for c in m['message']['content'] if c['type']=='tool_use']
            elif m['type']=='result':
                r['total']=time.time()-t; r['text']=' '.join(buf.split()); r['err']=m.get('is_error'); return r
if __name__=='__main__':
    model,eff=sys.argv[1],(sys.argv[2] if len(sys.argv)>2 else '')
    b=Brain(model,eff)
    for q in ["Salut Nemo, tu m'entends ?","Où en est le jeu ?","Ajoute une page de réservation au site de la boulangerie, et corrige les virages du jeu.","Fais plutôt la réservation avec Claude.","Merci, c'est tout."]:
        r=b.ask(q); print(f"{model}/{eff} first={r['first'] or -1:.2f} sentence={r['sentence'] or -1:.2f} total={r['total']:.2f} err={r['err']} tools={r['tools']} | {r['text'][:230]}",flush=True)
    b.p.stdin.close()
