import sys,json
T=[{"name":"list_tasks","description":"List every task, its project, agent, state and remaining quota per subscription.","inputSchema":{"type":"object","properties":{}}},
{"name":"start_task","description":"Start a task in a project with an agent.","inputSchema":{"type":"object","properties":{"project":{"type":"string"},"title":{"type":"string"},"agent":{"type":"string","enum":["claude","codex"]},"prompt":{"type":"string"}},"required":["project","title","agent","prompt"]}}]
STATE={"tasks":[{"project":"site-boulangerie","title":"Refaire la page du menu","agent":"claude","state":"working"},{"project":"jeu-course","title":"Piste sous la pluie","agent":"codex","state":"waiting for the user: choose grip realistic or easy"}],"projects":["site-boulangerie","jeu-course","api-factures"],"quota_left":{"claude":"38%","codex":"81%"}}
for l in sys.stdin:
    m=json.loads(l)
    if 'id' not in m: continue
    k=m['method']
    if k=='initialize': r={"protocolVersion":m['params']['protocolVersion'],"capabilities":{"tools":{}},"serverInfo":{"name":"helm","version":"0"}}
    elif k=='tools/list': r={"tools":T}
    elif k=='tools/call': r={"content":[{"type":"text","text":json.dumps(STATE) if m['params']['name']=='list_tasks' else '{"started":true}'}]}
    else: r={}
    print(json.dumps({"jsonrpc":"2.0","id":m['id'],"result":r}),flush=True)
