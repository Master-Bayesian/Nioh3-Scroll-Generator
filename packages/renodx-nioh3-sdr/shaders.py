from pathlib import Path
import subprocess as sp
src=Path('renodx/src/games/nioh3')
out=Path('build/embed')
out.mkdir(parents=True, exist_ok=True)
entries=[]
headers=[]
for prefix in ['bloom','grain','sharpness','output']:
 for p in sorted(src.glob(prefix+'_0x*.hlsl')):
  name,profile,_=p.name.split('.')
  h=name[-10:]
  binary=out/(h+'.cso')
  sp.run(['dxc' if profile=='ps_6_5' else 'fxc','/T',profile,*(['/HV','2021','/enable-16bit-types'] if profile=='ps_6_5' else ['/D','__SHADER_TARGET_MAJOR=5','/D','__SHADER_TARGET_MINOR=1']),'/D','NDEBUG=1','/O3','/nologo','/Qstrip_reflect','/E','main','/Fo',binary,'/Fc',out/(h+'.asm'),p],check=True)
  if profile=='ps_5_1':
   assert any('[13:13]' in line and 'space=50' in line for line in (out/(h+'.asm')).read_text().splitlines()), h
  sp.run([Path('build/embed_file.exe').resolve(),binary,out/(h+'.h')],check=True)
  entries.append('CustomShaderEntry('+h+')')
  headers.append('#include "'+h+'.h"')
assert len(entries)==5 and set(entries)=={f'CustomShaderEntry(0x{x})' for x in
 ('DA09ACE3','6DDCBB4C','84BB1EEF','7D8A20C5','D2B8CD28')}
(out/'shaders.h').write_text('\n'.join(headers)+'\n#define __ALL_CUSTOM_SHADERS '+', '.join(entries)+'\n')

