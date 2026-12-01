# Experimental inactivity policy simulation. Arithmetic on the policy only, not player behaviour.
import math
CFG=dict(bank_init=42,bank_per_match=42,bank_max=42,decay_per_day=5,decay_cap=120,floor=1100,
         sigma_min=50,sigma_max=350,sigma_days_to_max=100,qualify_gap=200)
def sim(days_events,R0=1500,cfg=CFG,qualifying=True):
    """days_events: dict day-> opp rating (one match that day). Returns per-day (R,sigma,bank)."""
    R=R0;bank=cfg['bank_init'];since=0;decayed=0;out=[];last=0
    c=math.sqrt((cfg['sigma_max']**2-cfg['sigma_min']**2)/cfg['sigma_days_to_max'])
    sigma=cfg['sigma_min'];N=max(days_events)+1 if days_events else 0
    return R,bank,c
def run(name,schedule,total,R0=1500,qual=True,cfg=CFG):
    R=R0;bank=cfg['bank_init'];decayed=0;inactive=0;sig=cfg['sigma_min']
    c=math.sqrt((cfg['sigma_max']**2-cfg['sigma_min']**2)/cfg['sigma_days_to_max']);hist=[]
    for d in range(total):
        if d in schedule:
            opp=schedule[d];ok=(abs(opp-R)<=cfg['qualify_gap']) or not qual
            if ok:bank=min(cfg['bank_max'],bank+cfg['bank_per_match'])
            inactive=0;decayed=0;sig=max(cfg['sigma_min'],sig*0.9)  # a match shrinks uncertainty
            continue
        inactive+=1;sig=min(cfg['sigma_max'],math.sqrt(sig**2+c**2))
        if bank>0:bank-=1
        elif R>cfg['floor'] and decayed<cfg['decay_cap']:
            step=min(cfg['decay_per_day'],R-cfg['floor'],cfg['decay_cap']-decayed);R-=step;decayed+=step
        hist.append((d,R,round(sig),bank))
    return R,round(sig),bank,decayed
rows=[]
rows.append(("short absence 14d",run("a",{0:1500},15)))
rows.append(("absence 28d",run("b",{0:1500},29)))
rows.append(("absence 60d",run("c",{0:1500},61)))
rows.append(("absence 180d (cap check)",run("d",{0:1500},181)))
rows.append(("absence 180d, start 1200 (floor check)",run("e",{0:1200},181,R0=1200)))
rows.append(("plays every 20d vs similar rival, 200d",run("f",{d:1500 for d in range(0,200,20)},200)))
rows.append(("plays every 20d vs weak rival (1100), rule ON",run("g",{d:1100 for d in range(0,200,20)},200,qual=True)))
rows.append(("plays every 20d vs weak rival (1100), rule OFF",run("h",{d:1100 for d in range(0,200,20)},200,qual=False)))
rows.append(("plays every 40d vs similar rival, 200d",run("i",{d:1500 for d in range(0,200,40)},200)))
print("scenario | R after | uncertainty | bank left | total decayed (R start 1500 unless noted)")
for n,r in rows:print(f"{n} | {r[0]} | {r[1]} | {r[2]} | {r[3]}")
