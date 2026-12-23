import subprocess,re,time,wave,sys,os,numpy as np,warnings
warnings.filterwarnings('ignore')
from piper import PiperVoice,SynthesisConfig
from brain import Brain
W=os.getcwd(); SIL=.6; R=22050
v=PiperVoice.load('v/fr_FR-upmc-medium.onnx')
def syn(x):
    t=time.time(); a=np.concatenate([c.audio_int16_array for c in v.synthesize(x,syn_config=SynthesisConfig(speaker_id=1))]); return a,time.time()-t
syn('Bonjour.')
b=Brain('sonnet','low'); b.ask('Bonjour, réponds juste : prêt.')
out=[np.zeros(int(R*.4),np.int16)]
for i in range(4):
    w=wave.open(f'u{i}.wav'); u=np.frombuffer(w.readframes(w.getnframes()),np.int16); assert w.getframerate()==R
    s=subprocess.run(['./target/release/examples/verify',W+'/parakeet-ultra-q8',f'u{i}.wav'],capture_output=True,text=True).stdout
    stt=int(re.search(r'inference_ms=(\d+)',s)[1])/1000; txt=re.search(r'transcript="(.*)"',s)[1]
    r=b.ask(txt); m=re.match(r'(.*?[.!?…])\s*(.*)',r['text']); a1,t1=syn(m[1]); rest=m[2]
    d=SIL+stt+r['sentence']+t1
    out+=[u,np.zeros(int(R*d),np.int16),a1]
    if rest:
        a2,t2=syn(rest); ready=stt+r['total']+t2; gap=max(.25,ready-(stt+r['sentence']+t1+len(a1)/R)); out+=[np.zeros(int(R*gap),np.int16),a2]
    out.append(np.zeros(int(R*.9),np.int16))
    print(f"délai {d:.2f}s = silence {SIL} + écoute {stt:.2f} + cerveau {r['sentence']:.2f} + voix {t1:.2f} | {txt} -> {r['text']}",flush=True)
w=wave.open('conversation.wav','wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(R); w.writeframes(np.concatenate(out).tobytes()); w.close(); b.p.stdin.close()
