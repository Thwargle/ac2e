"""Kehan starter quest over real UDP, production NPCs and native quarry location.

The isolated training fixture supplies earned buying money; all quest items come
from actual conversations/harvesting. No production character store is touched.
"""
import argparse
from pathlib import Path
from test_expansion_characters import port_pair
import json
import math
import os
import subprocess
import time
import uuid
import test_crafting as craft
from test_professions import owned, execute
from test_gameplay import status_grant, until
from test_network import ROOT, SERVER, DAT_DIRECTORY
from prepare_content import prepare

MILLER, WARDER, WINDMILL = 0x470015c4, 0x470015c2, 0x470015ce
MAP, GEAR, GLYPH, STONE, HAMMER = 0x47002fa8, 0x470015b0, 0x470010a0, 0x470010f4, 0x47002dec
QUEST, REFERRAL = 0x400000c7, 0x400000cb
QUEST_POINTS, BASE_VIGOR, MAX_VIGOR = 0x7ac20003, 0x101, 0x108
RENEWED_FOCUS = 0x6f00022a

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--later',action='store_true')
    parser.add_argument('--client-data',default=str(DAT_DIRECTORY))
    parser.add_argument('--whole-stack',action='store_true')
    # Observed starter reward policy, exercised at each boundary after
    # completing the repair with an ordinary low-level character.
    awards={16:200,17:170,18:140,19:110,20:80,21:50,22:20,23:2}
    parser.add_argument('--turn-in-level',type=int,choices=awards)
    args=parser.parse_args()
    award=awards.get(args.turn_in_level,200)
    patched=not Path(args.client_data).samefile(DAT_DIRECTORY)
    craft.PORT = port_pair()
    focus_did = 0x6f001b1f if args.later else RENEWED_FOCUS
    local = {MAP:0x47001425, GEAR:0x47001423, GLYPH:0x470010b5,
             STONE:0x470006c6, HAMMER:0x47000cc3, 0x470010f3:0x470006c1,
             MILLER:0x47002fbc, WARDER:0x47002fa9, WINDMILL:0x47002de8} if patched else {}
    def matching(p,did):
        return owned(p,local.get(did,did))
    run=ROOT/'Saved/AC2NetworkTests'/('windmill-'+uuid.uuid4().hex);run.mkdir(parents=True)
    print(run,flush=True)
    prepare(DAT_DIRECTORY,run/'prepared.tsv')
    rows=[l.split('\t') for l in (run/'prepared.tsv').read_text().splitlines() if l.startswith('8140')]
    actors={}
    for did in (MILLER,WARDER,WINDMILL):
        matches=[r for r in rows if int(r[1],16)==did]
        assert len(matches)==1,(hex(did),matches)
        actors[did]=matches[0]
    content,encounters=craft.fixture(run)
    content.write_text('pyrealium-world-v4\n'+''.join(l+'\t-\n' for l in content.read_text().splitlines()[1:])+''.join('\t'.join(r)+'\n' for r in actors.values()))
    with content.open('a') as f:
        for n,entity,visual in [(0,0x4700082c,0x1f00065a),(1,0x4700082d,0x1f00056a)]:
            f.write(f'{0x8140000000030B00+n:016x}\t{entity:08x}\t{visual:08x}\t02990109\t60\t240\t-44.606205\t1\t0\t0\t0\t-\t-\n')
    peers=[];server=None
    def start(log):
        s=subprocess.Popen([str(SERVER),'serve','--bind',f'127.0.0.1:{craft.PORT}','--account','local',
            '--data',str(run/'world'),'--game-data',str(DAT_DIRECTORY),'--content',str(content),
            '--encounters',str(encounters),'--initialize-ui','true','--portals','false','--lifestones','false','--test-map-travel','true','--seconds','240'],
            env=dict(os.environ,PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1'),stdout=log,stderr=log,creationflags=0x08000000)
        time.sleep(1);assert s.poll() is None,(run/'server.log').read_text();return s
    def stop():
        if server and server.poll() is None:
            pending=run/'world/stop.pending'
            pending.write_text('stop\n')
            pending.replace(run/'world/stop.request')
            assert server.wait(timeout=30)==0
    def connect(character=None):
        p=craft.Peer();peers.append(p)
        p.send('connect',host='127.0.0.1',port=craft.PORT,account='local',version='7230' if args.later else '7148',
               dat_directory=args.client_data)
        p.wait('characters')
        if character is None:
            p.send('create',name='Kehan Apprentice',start_area=0,race=1,sex=4096,physical=[[1,1],[2,1]])
            character=p.wait('created')['character']['id']
        p.id=character;p.send('enter',id=p.id);p.wait('player');p.send('ready')
        p.wait('status',lambda e:e['phase']=='world');until(p,0,'inventory')
        return p
    def leave(p):
        mark=len(p.events);p.send('logout',id=p.id);until(p,mark,'selection');p.close()
    def at(p,did,distance=.5):
        row=actors[did];pos=list(map(float,row[4:7]));pos[0]+=distance
        if did==WINDMILL and distance==.5:
            # The pivot is inside the mill. Use the two captured approaches.
            pos=[37.652,46.665,149.579] if args.whole_stack else [33.801,43.323,149.579]
        cell=int(row[3],16);dx,dy=math.floor(pos[0]/160),math.floor(pos[1]/160)
        pos[0]-=dx*160;pos[1]-=dy*160
        cell=(((cell>>24)+dx)<<24)|((((cell>>16)&255)+dy)<<16)|(int(pos[0]/20)*8+int(pos[1]/20)+1)
        p.send('move',cell=cell,position=pos,heading=0,motion=[0,0,0]);time.sleep(.3)
        obj=until(p,0,'object',lambda e:e['id']==str(int(row[0],16)))
        assert obj['entity']==local.get(did,did),obj
        if did==WINDMILL:
            assert obj['placement']['cell']==0x8ebb000b
            assert math.dist(obj['placement']['position'],[34.097698,50.1366,148.144])<.001
            assert obj['visual']['aspects']==[dict(aspect,value=0)],obj
    aspect={'table':0x200001b0 if patched else 0x2000025f,'key':0x4100000c}
    def use(p,i,target='0'):
        time.sleep(1.6);mark=len(p.events);p.send('use',item=i,target=target);return mark
    def npc(p,did):return use(p,str(int(actors[did][0],16)))
    def give(p,did,item,slot,quantity=1):
        time.sleep(1.2);mark=len(p.events)
        p.send('give_item',id=item,target=str(int(actors[did][0],16)),quantity=quantity,
               recipient_type=0x2004f,**{'from':slot})
        return mark
    def phase(p,mark,value,qid=QUEST):
        event=until(p,mark,'quests',lambda e:any(q['id']==qid and q['phase']==value for q in e['items']))
        return next(q for q in event['items'] if q['id']==qid and q['phase']==value)
    def focus(p, mark):
        buff = status_grant(p, mark, focus_did, 17)
        assert buff['duration'] == 10800 and buff['flags'] == 0x42, buff
        base = next(int(e['value']) for e in reversed(p.events)
                    if e.get('event') == 'quality' and e['key'] == BASE_VIGOR and e['table'] == 4
                    and e.get('id') is None)
        until(p, mark, 'quality', lambda e: e['key'] == MAX_VIGOR and e.get('id') is None
              and int(e['value']) == base + 40)
        return buff['cast']
    try:
        with (run/'server.log').open('w') as log:
            server=start(log);p=connect();character=p.id
            craft.prepare_practice(p)
            time.sleep(.4);mark=len(p.events);p.send('use',item=craft.VENDOR,target='0')
            offer=next(o for o in until(p,mark,'shop')['offers'] if o['entity']==0x470010f3)
            time.sleep(.4);p.send('shop_buy',vendor=craft.VENDOR,offer=offer['id'])
            until(p,mark,'object',lambda e:e.get('entity')==local.get(0x470010f3,0x470010f3) and e.get('container')==p.id)
            p.send('shop_close',vendor=craft.VENDOR);time.sleep(1.1)
            for _ in range(7):
                _,reply=execute(p,0x6f002855,1,{2:matching(p,0x470010f3)[0]['id']})
                if reply['error']==0:break
            assert reply['error']==0,'Rock Hammer crafting failed seven times'
            hammer=matching(p,HAMMER)[0]['id']
            at(p,MILLER,8);mark=npc(p,MILLER);until(p,mark,'chat',lambda e:'four metres' in str(e))
            at(p,MILLER);mark=len(p.events);p.send('combat',enabled=True);until(p,mark,'combat',lambda e:e['enabled'])
            mark=npc(p,MILLER);until(p,mark,'chat',lambda e:'out of combat' in str(e))
            mark=len(p.events);p.send('combat',enabled=False);until(p,mark,'combat',lambda e:not e['enabled'])
            mark=npc(p,MILLER);accepted=phase(p,mark,1)
            if args.later:
                recipe=0x6f005d72
                registry=until(p,mark,'craft_registry',lambda e: recipe in e['recipes'])
                if patched:
                    assert any(r['id']==recipe and not r['ingredients'] for r in registry['catalog']),registry
                    mark,reply=execute(p,recipe,0,{})
                    assert reply['error']==0,reply
                else:
                    # Stock 7230 lacks the patched survey recipe. Recover the
                    # map from the Miller as a player with this DAT would.
                    mark=npc(p,MILLER)
                    until(p,mark,'object',lambda e:e.get('entity')==MAP and e.get('container')==p.id)
            survey=matching(p,MAP)[0]
            assert accepted['expires'] and 86390<=accepted['remaining']<=86400,accepted
            mark=npc(p,MILLER);until(p,mark,'chat',lambda e:'Map' in str(e));assert len(matching(p,MAP))==1
            # January 16 #15822: return the survey map to the Miller. The
            # portal takes the player partway and leaves the same usable map.
            original=until(p,0,'inventory_acquired',lambda e:e['id']==survey['id'] and e['owner']==p.id)
            mark=give(p,MILLER,survey['id'],original['slot'])
            until(p,mark,'portal_space',lambda e:e['active'])
            until(p,mark,'fx',lambda e:e['id']==p.id and e['fx']==0x41000010)
            returned=until(p,mark,'inventory_acquired',lambda e:e['id']==survey['id'] and e['owner']==p.id)
            assert returned['from']==str(int(actors[MILLER][0],16)) and returned['slot']==original['slot'],returned
            until(p,mark,'portal_space',lambda e:not e['active'])
            landing=until(p,mark,'position',lambda e:e['id']==p.id and e['cell']==0x8fb40015)
            assert math.dist(landing['position'],[40.4,81,108.54505])<.02,landing
            p.send('ready')
            until(p,mark,'stop_fx',lambda e:e['id']==p.id and e['fx']==0x41000010)
            time.sleep(3.6)
            # January 16 survey messages before the successful Locate.
            for key in (0x0b6b893e,0x8d4763b1):
                mark=use(p,survey['id'])
                for expected in (0x382785d1,key):
                    msg=until(p,mark,'chat',lambda e: isinstance(e.get('text'),dict) and e['text'].get('key')==expected)
                    assert msg['text']['table']==(0x25001b52 if patched else 0x25007c5c) and msg['text']['resolved'],msg
                assert matching(p,MAP)[0]['id']==survey['id']
            native=json.loads((ROOT/'AC2E/emulator/content/windmill-v1.json').read_text())['map_location']
            cell=int(native[0]);land=[((cell>>24)*160+native[1])/20,(((cell>>16)&255)*160+native[2])/20]
            mark=len(p.events);p.send('chat',text=f'@maptravel {land[0]} {land[1]}',channel='say')
            until(p,mark,'position',lambda e:e['id']==p.id);time.sleep(2)
            mark=use(p,survey['id']);phase(p,mark,2)
            node=str(0x8190000000000000|(int(survey['id'])&0xffffffffffff))
            until(p,mark,'object',lambda e:e['id']==node)
            mark=use(p,node);until(p,mark,'chat',lambda e:'Gathered ' in str(e))
            stone=matching(p,STONE)[0];amount=stone['quantity'];assert 21<=amount<=29
            leave(p);stop();server=start(log);p=connect(character);restored=phase(p,0,2)
            assert restored['expires'] and 0<restored['remaining']<accepted['remaining']-2,restored
            until(p,0,'object',lambda e:e['id']==node)
            at(p,MILLER);mark=npc(p,MILLER);until(p,mark,'chat',lambda e:'Harvest the quarry' in str(e))
            assert matching(p,STONE)[0]['quantity']==amount
            assert matching(p,STONE)[0]['id']==stone['id']
            slot=until(p,0,'inventory')['items'].index(stone['id'])
            mark=give(p,MILLER,stone['id'],slot+1)
            until(p,mark,'chat',lambda e:'backpack slot' in str(e))
            assert not matching(p,GEAR)
            mark=give(p,MILLER,stone['id'],slot,amount if args.whole_stack else 1)
            phase(p,mark,3)
            if args.later:
                until(p,mark,'craft_remove_recipe',lambda e:e['recipe']==recipe)
            if args.whole_stack:
                assert not matching(p,STONE)
            else:
                until(p,mark,'quality',lambda e:e.get('id')==stone['id'] and e['key']==0x106 and int(e['value'])==amount-1)
            gear=matching(p,GEAR)[0]
            gear_slot=until(p,mark,'inventory_acquired',lambda e:e['id']==gear['id'] and e['owner']==p.id)['slot']
            mark=use(p,gear['id'],str(int(actors[MILLER][0],16)));until(p,mark,'chat',lambda e:'not waiting for Stone' in str(e))
            at(p,WINDMILL,12)
            mark=give(p,WINDMILL,gear['id'],gear_slot)
            until(p,mark,'chat',lambda e:'closer to the windmill' in str(e))
            assert matching(p,GEAR)[0]['id']==gear['id']
            at(p,WINDMILL)
            mill=str(int(actors[WINDMILL][0],16))
            mark=give(p,WINDMILL,gear['id'],gear_slot)
            phase(p,mark,4)
            change=until(p,mark,'visual',lambda e:e['id']==mill)
            assert change['visual']['did']==(0x1f000770 if patched else 0x1f000d95),change
            assert change['visual']['aspects']==[dict(aspect,value=1)],change
            assert not matching(p,GEAR)
            started=time.monotonic()
            mark=npc(p,WINDMILL)
            until(p,mark,'chat',lambda e:'new gear is in place' in str(e))
            reset=until(p,mark,'visual',lambda e:e['id']==mill,timeout=28)
            elapsed=time.monotonic()-started
            assert 18<=elapsed<=25 and reset['instance']==change['instance'],(elapsed,reset)
            assert reset['visual']['aspects']==[dict(aspect,value=0)],reset
            leave(p);stop()
            if args.turn_in_level:
                # Only the private test store is advanced, using the admin
                # XP event. No quest stage, item or reward is seeded.
                threshold={16:16515,17:23293,18:32836,19:46273,20:65193,21:91831,22:129250,23:181689}
                subprocess.run([str(SERVER),'player-state','--data',str(run/'world'),'--account','local',
                    '--character-id',str(character),'--event',f'x,{threshold[args.turn_in_level]}'],
                    check=True,env=dict(os.environ,PYREALIUM_UNREAL_LEGIONS_DATA='0' if args.later else '1'),
                    stdout=subprocess.DEVNULL,creationflags=0x08000000)
            server=start(log);p=connect(character);phase(p,0,4)
            level=int(until(p,0,'quality',lambda e:e['key']==0x12e and e['table']==4)['value'])
            if args.turn_in_level:
                assert level==args.turn_in_level,level
            before_xp=int(until(p,0,'quality',lambda e:e['key']==0x12c and e['table']==12)['value'])
            before_points=int(until(p,0,'quality',lambda e:e['key']==QUEST_POINTS)['value'])
            at(p,MILLER);mark=npc(p,MILLER);finished=phase(p,mark,0);referral=phase(p,mark,1,REFERRAL)
            assert f'earned {award} experience.' in finished['journal']['literal'],finished
            receipt=until(p,mark,'chat',lambda e:e['text'].get('key')==0xdaa117f4)
            assert int(receipt['text']['variables'][0]['value'])==award,receipt
            assert referral['expires'] and 172790<=referral['remaining']<=172800,referral
            assert not finished['expires'] and finished['remaining']==-1 and 71990<=finished['retry']<=72000,finished
            until(p,mark,'quality',lambda e:e['key']==0x12c and int(e['value'])==before_xp+award)
            until(p,mark,'quality',lambda e:e['key']==QUEST_POINTS and int(e['value'])==before_points+150)
            cast=focus(p,mark)
            until(p,mark,'object',lambda e:e.get('entity')==local.get(GLYPH,GLYPH) and e.get('container')==p.id)
            mark=npc(p,MILLER);until(p,mark,'chat',lambda e:'20 hours' in str(e));assert len(matching(p,GLYPH))==1
            at(p,WARDER);mark=npc(p,WARDER);phase(p,mark,0,REFERRAL);phase(p,mark,1,0x400000d0)
            until(p,mark,'chat',lambda e:e.get('text',{}).get('key')==0xad7154ad and 'Drudge' in str(e))
            until(p,mark,'craft_registry',lambda e:0x6f001f0f in e['recipes'])
            leave(p);stop();server=start(log);p=connect(character);restored=phase(p,0,0);phase(p,0,0,REFERRAL)
            assert f'earned {award} experience.' in restored['journal']['literal'],restored
            assert int(until(p,0,'quality',lambda e:e['key']==0x12c and e['table']==12)['value'])==before_xp+award
            assert int(until(p,0,'quality',lambda e:e['key']==QUEST_POINTS)['value'])==before_points+150
            assert abs(focus(p,0)-cast)<2,'Restart changed the Renewed Focus cast time'
            phase(p,0,1,0x400000d0)
            human={0x6f001f0f,0x6f001f13,0x6f001f14}
            registry=until(p,0,'craft_registry',lambda e:human.issubset(e['recipes']))
            assert set(range(0x6f001f0f,0x6f001f15)).intersection(registry['recipes'])==human
            assert 0x6f005d72 not in registry['recipes']
            assert {r['id'] for r in registry['catalog'] if r['id'] in human}==human
            assert len(matching(p,GLYPH))==1
            if args.whole_stack:
                assert not matching(p,STONE)
            else:
                remaining=matching(p,STONE)[0]
                assert remaining['quantity']==amount-1 and remaining['id']==stone['id']
                assert until(p,0,'inventory')['items'].index(stone['id'])==slot
            leave(p)
        report={'result':'PASS','turn_in_level':level,'award':award,'reset_seconds':round(elapsed,3),'checks':['one production Miller, Warder and grounded windmill receiver',
            'crafted Rock Hammer; native map destination and quarry harvest','range, combat and wrong hand-ins rejected',
            'Miller returns the map through portal space', 'map and quarry ownership persist through restart','whole stack given' if args.whole_stack else 'one Stone spent, original stack retained',
            f'gear repair, {award} XP, 150 quest points, glyph, Esper referral',
            'Renewed Focus owner effect and +40 maximum vigor persist across restart with original cast time',
            'three restarts preserve phases, items and no duplicate payout']}
        (run/'result.json').write_text(json.dumps(report,indent=2));print(json.dumps(report));print('Evidence:',run)
    finally:
        for n,p in enumerate(peers):
            (run/f'peer-{n}.json').write_text(json.dumps(p.events));p.close()
        stop()

if __name__=='__main__':main()
