import sys,time,wave,numpy as np
from piper import PiperVoice,SynthesisConfig
t=time.time(); v=PiperVoice.load('v/fr_FR-upmc-medium.onnx'); print(f'load {time.time()-t:.2f}')
def save(text,sp,f):
    t=time.time(); first=None; a=[]
    for c in v.synthesize(text,syn_config=SynthesisConfig(speaker_id=sp)):
        first=first or time.time()-t; a.append(c.audio_int16_bytes)
    b=b''.join(a); w=wave.open(f,'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(c.sample_rate); w.writeframes(b); w.close()
    return first,time.time()-t,len(b)/2/c.sample_rate
U=["Salut Nemo, tu m'entends ?","Où en est le jeu ?","Ajoute une page de réservation au site de la boulangerie, et corrige les virages du jeu.","Fais plutôt la réservation avec Claude, puis fusionne la branche main sur GitHub."]
save('Chauffe.',1,'/dev/null') if 0 else None
for i,x in enumerate(U): save(x,0,f'u{i}.wav')
for x in ["Ok, je regarde.","C'est parti. Claude prend la réservation, Codex les virages."]:
    for k in range(2): print('tts first %.2f total %.2f audio %.2f'%save(x,1,'n.wav'),x)
