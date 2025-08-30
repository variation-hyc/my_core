import os

base_address = 0x80400000
step = 0x20000 # which means the bin file cannot be bigger than step!
linker = 'src/linker.ld'

app_id = 0
apps = os.listdir('src/bin')
apps.sort()
#print(f"All apps are: {apps}")

for app in apps:
    app = app[:app.find('.')] # cut off 'rs' suffix
    if app == '':
        continue
    # print(f"Attempting to build app: '{app}'") 
    lines = []
    lines_before = []
    with open(linker ,'r') as f:
        for line in f.readlines():
            lines_before.append(line)
            line = line.replace(hex(base_address), hex(base_address + step * app_id))
            lines.append(line)
    with open(linker, 'w+') as f:
        f.writelines(lines)
    os.system('cargo build --bin %s --release' % app) # bulid with 
    print('[build.py] application %s start with address %s' %(app, hex(base_address+step*app_id)))
    with open(linker, 'w+') as f: # restore linker.ld 
        f.writelines(lines_before)
    app_id += 1