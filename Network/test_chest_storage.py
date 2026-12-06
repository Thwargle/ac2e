"""Exercise chest deposits, pickups and bulk loot over UDP across AC2E restarts."""
import os
import subprocess
import uuid
from contextlib import ExitStack, contextmanager
from test_gameplay import until
from test_network import DAT_DIRECTORY, Peer, ROOT, SERVER
from test_services import CHEST, fixture


def main():
    run = ROOT / "Saved/AC2NetworkTests" / ("chest-" + uuid.uuid4().hex)
    run.mkdir(parents=True)
    world = run / "world"
    content = fixture(run, isolated=True)
    port = 19487

    @contextmanager
    def running():
        with (run / "server.log").open("a") as log:
            args = [str(SERVER), "serve", "--bind", f"127.0.0.1:{port}", "--account", "local",
                    "--data", str(world), "--game-data", str(DAT_DIRECTORY), "--content", str(content),
                    "--initialize-ui", "true", "--encounters", "none", "--seconds", "120"]
            server = subprocess.Popen(args, env=dict(os.environ, PYREALIUM_UNREAL_LEGIONS_DATA="1"),
                                      stdout=log, stderr=log, creationflags=0x08000000)
            try:
                with ExitStack() as clients:
                    def login(name=None, player=None):
                        p = Peer()
                        clients.callback(p.close)
                        p.send("connect", host="127.0.0.1", port=port, account="local")
                        p.wait("characters")
                        if name:
                            p.send("create", name=name, start_area=0, race=1, sex=4096, physical=[[1,1],[2,1]])
                            player = p.wait("created")["character"]["id"]
                        p.id = player
                        p.send("enter", id=player)
                        p.wait("player")
                        p.send("ready")
                        until(p, 0, "status", lambda e: e["phase"] == "world")
                        inventory = until(p, 0, "inventory")
                        p.bag = inventory["items"]
                        p.gold = inventory["gold"]
                        until(p, 0, "object", lambda e: e["id"] == CHEST)
                        return p
                    yield login
            finally:
                if server.poll() is None:
                    (world / "stop.request").write_text("stop\n")
                    server.wait(timeout=15)
                assert server.returncode == 0, (run / "server.log").read_text()[-2000:]

    def opened(p):
        start = len(p.events)
        p.send("use", item=CHEST, target="0")
        return until(p, start, "container_state", lambda e: e["id"] == CHEST and e["open"])["items"]

    def object_at(p, mark, owner):
        return until(p, mark, "object", lambda e: e.get("container") == owner and e.get("entity") == 0x470027a3)

    with running() as login:
        owner = login("Chest Owner").id
        taker = login("Chest Taker").id
    # Grant Hide with the native DAT cap through the existing offline operator command.
    subprocess.run([str(SERVER), "inventory-grant", "--data", str(world), "--account", "local",
                    "--game-data", str(DAT_DIRECTORY), "--character-id", owner, "--id", "470027a3",
                    "--visual-did", "1f000234", "--quantity", "100000", "--stack-limit", "1000000"], check=True)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        stack = object_at(a, 0, owner)
        iid = stack["id"]
        assert stack["quantity"] == 100000 and iid in a.bag
        def deposit(quantity):
            a.send("deposit_item", id=iid, target=CHEST, recipient_type=0x103, to=0, quantity=quantity, **{"from":a.bag.index(iid)})
        start = len(a.events)
        deposit(100000)
        until(a, start, "chat", lambda e: "Open the chest" in str(e))
        assert opened(a) == opened(b) == []
        start = len(a.events)
        deposit(100001)
        until(a, start, "chat", lambda e: "stack changed" in str(e))
        start, other = len(a.events), len(b.events)
        deposit(100000)
        until(a, start, "inventory_acquired", lambda e:e["id"]==iid and e["status"]==0 and e["from"]==owner and e["owner"]==CHEST)
        assert object_at(b, other, CHEST)["quantity"] == 100000
        assert until(b, other, "container_state")["items"] == [iid]
    subprocess.run([str(SERVER), "compact-data", "--data", str(world)], check=True)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert iid not in a.bag and iid not in b.bag
        assert opened(a) == opened(b) == [iid]
        stack = object_at(b, 0, CHEST)
        assert stack["id"] == iid and stack["quantity"] == 100000
        start, other = len(b.events), len(a.events)
        b.send("use", item=iid, target="0")
        taken = object_at(b, start, taker)
        assert taken["id"] == iid and taken["quantity"] == 100000
        until(b, start, "inventory_acquired", lambda e:e["id"]==iid and e["status"]==0 and e["from"]==CHEST and e["owner"]==taker)
        assert until(a, other, "container_state")["items"] == []
        a.send("use", item=iid, target="0")
        until(a, other, "chat", lambda e:"no longer in this chest" in str(e))
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert iid not in a.bag and b.bag.count(iid) == 1 and opened(b) == []
        assert object_at(b, 0, taker)["quantity"] == 100000
    print(f"PASS: single-stack deposit, restart and pickup preserved 100,000 Hide, IID {iid}.")
    # Exercise both bulk operations using ordinary client commands. Offline grants
    # only set up the full backpack and four identified, DAT-backed chest items.
    def grant(player, definition, visual, quantity=1, stack_limit=None):
        stack_args = ["--quantity", str(quantity), "--stack-limit", str(stack_limit)] if stack_limit else []
        result = subprocess.run([str(SERVER), "inventory-grant", "--data", str(world), "--account", "local",
                                 "--game-data", str(DAT_DIRECTORY), "--character-id", player, "--id", definition,
                                 "--visual-did", visual, *stack_args], check=True, capture_output=True, text=True)
        return str(int(result.stdout.split("Development grant: ")[1].split(";")[0], 16))

    def deposit_item(p, item, contents, quantity=1):
        since = len(p.events)
        slot = p.bag.index(item)
        p.send("deposit_item", id=item, target=CHEST, recipient_type=0x103, to=len(contents),
               quantity=quantity, **{"from":slot})
        until(p, since, "inventory_acquired", lambda e:e["id"]==item and e["owner"]==CHEST)
        contents.append(item)
        until(p, since, "container_state", lambda e: e["items"] == contents)
        p.bag.pop(slot)

    def bulk(p, command, taken, left, detail=0, status=0, gold=None):
        since = len(p.events)
        p.send(command, id=CHEST)
        event = until(p, since, "inventory_bulk", lambda e:e["id"]==CHEST and e["owner"]==p.id)
        assert (event["transmute"],event["items"],event["remaining"],event["detail"],event["status"],event.get("gold")) == (
            command=="transmute_loot",taken,left,detail,status,gold), event
        return since

    orb = ("470013cf", "1f0019ed")  # Item_Value 10
    mucor = ("47001744", "1f000e37")  # Item_IsQuestItem
    first, second, protected, last = [grant(owner,*profile) for profile in (orb,orb,mucor,orb)]
    slots = 78 - len(b.bag)
    assert slots > 1
    for _ in range(slots - 1):
        grant(taker,*orb)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert len(b.bag) == 77
        before = b.gold
        contents = opened(a)
        assert contents == []
        for item in (first, second, protected, last):
            deposit_item(a, item, contents)
        bulk(b, "transmute_loot", [], contents, detail=1052, status=1052, gold=0)
        assert opened(b) == contents
        other = len(a.events)
        mark = bulk(b, "loot", [first], [second,protected,last], detail=1085)
        until(b, mark, "inventory_acquired", lambda e:e["id"]==first and e["owner"]==b.id)
        owners=[e["value"] for e in b.events[mark:] if e.get("event")=="quality" and e.get("id")==first and e["key"]==0x102]
        assert owners==["0",b.id],owners
        assert until(a, other, "container_state")["items"] == [second,protected,last]
        mark=bulk(b, "loot", [], [second,protected,last], detail=1085, status=1085)
        failures=[(e["id"],e["status"],e["slot"]) for e in b.events[mark:] if e.get("event")=="inventory_acquired"]
        assert failures==[(iid,1085,78) for iid in (second,protected,last)],failures
        assert opened(b) == [second,protected,last]
    # Replay the partial Take All journal before converting the two eligible items.
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert len(b.bag)==78 and b.bag.count(first)==1 and b.gold==before
        assert opened(a)==opened(b)==[second,protected,last]
        other=len(a.events)
        mark=bulk(b, "transmute_loot", [second,last], [protected], detail=1105, gold=20)
        assert until(b,mark,"bag")["items"]==b.bag
        moves=[(e["id"],e["slot"],e["status"]) for e in b.events[mark:] if e.get("event")=="inventory_transmute_move"]
        assert moves==[(second,0,0),(last,0,0)],moves
        assert [e["value"] for e in b.events[mark:] if e.get("event")=="quality" and e.get("key")==0xc1c]==[before+10,before+20]
        assert until(a,other,"container_state")["items"] == [protected]
        bulk(b, "transmute_loot", [], [protected], detail=1105, status=1105, gold=0)
    subprocess.run([str(SERVER), "compact-data", "--data", str(world)], check=True)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert len(b.bag)==78 and b.gold==before+20 and b.bag.count(first)==1
        assert all(x not in a.bag+b.bag for x in (second,last,protected))
        assert opened(a)==opened(b)==[protected]
        bulk(a, "loot", [protected], [])
        bulk(a, "loot", [], [])
        bulk(b, "transmute_loot", [], [], gold=0)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert a.bag.count(protected)==1 and b.gold==before+20
        contents=opened(a)
        assert opened(b)==contents==[]
        deposit_item(a,protected,contents)
        deposit_item(b,first,contents)
        mark=bulk(a,"loot",[protected,first],[])
        receipts=[e["id"] for e in a.events[mark:] if e.get("event")=="inventory_acquired" and e["status"]==0]
        assert receipts==[protected,first],receipts
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert a.bag.count(first)==a.bag.count(protected)==1 and first not in b.bag and opened(b)==[]
    print(f"PASS: partial and full Take All, full-pack Transmute All, protected item, observer, retry and restart. {run}")

    def send_hide(p, quantity, destination=0):
        p.send("deposit_item", id=iid, target=CHEST, recipient_type=0x103,
               to=destination, quantity=quantity, **{"from": p.bag.index(iid)})

    def quantity_update(p, since, item, expected):
        until(p, since, "quality", lambda e: e["id"] == item and e["key"] == 0x106 and e["value"] == expected)

    # Split a 32-bit quantity directly into the chest, retaining the bag IID.
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == []
        mark, other = len(b.events), len(a.events)
        send_hide(b, 70001)
        split = until(b, mark, "inventory_acquired", lambda e: e["source_item"] == iid)
        child = split["id"]
        assert child not in ("0", iid) and split["source_retained"] and split["status"] == 0
        quantity_update(b, mark, iid, 29999)
        assert object_at(a, other, CHEST)["id"] == child
        assert until(a, other, "container_state")["items"] == [child]

    # Replay the split before merging part of the same original stack.
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [child]
        src, dest = object_at(b, 0, taker), object_at(a, 0, CHEST)
        assert (src["id"], src["quantity"], dest["id"], dest["quantity"]) == (iid, 29999, child, 70001)
        mark, other = len(b.events), len(a.events)
        send_hide(b, 12345)
        merged = until(b, mark, "inventory_acquired", lambda e: e["source_item"] == iid)
        assert merged["status"] == 0 and merged["merged"] and merged["source_retained"]
        quantity_update(b, mark, iid, 17654)
        quantity_update(a, other, child, 82346)

    subprocess.run([str(SERVER), "compact-data", "--data", str(world)], check=True)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [child]
        src, dest = object_at(b, 0, taker), object_at(a, 0, CHEST)
        assert (src["id"], src["quantity"], dest["id"], dest["quantity"]) == (iid, 17654, child, 82346)
        mark, other = len(b.events), len(a.events)
        send_hide(b, 17654)
        merged = until(b, mark, "inventory_acquired", lambda e: e["source_item"] == iid)
        assert merged["merged"] and not merged.get("source_retained") and merged["status"] == 0
        quantity_update(a, other, child, 100000)
        # Retrying a consumed source cannot change either quantity.
        mark = len(b.events)
        send_hide(b, 17654)
        until(b, mark, "chat", lambda e: "stack changed" in str(e))

    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert iid not in a.bag + b.bag and child not in a.bag + b.bag
        assert opened(a) == opened(b) == [child]
        dest = object_at(a, 0, CHEST)
        assert (dest["id"], dest["quantity"]) == (child, 100000)
        mark = len(a.events)
        a.send("use", item=child, target="0")
        taken = object_at(a, mark, owner)
        assert (taken["id"], taken["quantity"]) == (child, 100000)

    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(b) == [] and iid not in a.bag + b.bag and child not in b.bag
        assert a.bag.count(child) == 1 and object_at(a, 0, owner)["quantity"] == 100000
    print(f"PASS: source {iid}, split destination {child}; partial merge, whole merge and pickup survived restart.")

    # Make a fresh 100,000-unit chest source and leave the taker one free cell.
    while len(b.bag) < 77:
        b.bag.append(grant(taker, *orb))
    assert len(b.bag) == 77

    def withdraw(p, source, quantity, slot):
        mark = len(p.events)
        p.send("withdraw_item", id=source, container=CHEST, quantity=quantity, to=slot,
               recipient_type=0x1f, **{"from": 0})
        return until(p, mark, "inventory_acquired", lambda e: e["source_item"] == source), mark

    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == []
        mark = len(a.events)
        a.send("deposit_item", id=child, target=CHEST, recipient_type=0x103, to=0, quantity=100000,
               **{"from": a.bag.index(child)})
        until(a, mark, "container_state", lambda e: e["items"] == [child])
        mark = len(a.events)
        result, since = withdraw(b, child, 70001, 77)
        split_id = result["id"]
        assert result["status"] == 0 and result["source_retained"] and split_id not in (child, iid, "0")
        assert (object_at(b, since, taker)["id"], result["slot"]) == (split_id, 77)
        quantity_update(a, mark, child, 29999)
        assert until(a, mark, "container_state")["items"] == [child]

    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert len(b.bag) == 78 and b.bag[77] == split_id and child not in a.bag + b.bag
        assert opened(a) == opened(b) == [child]
        assert object_at(a, 0, CHEST)["quantity"] == 29999
        assert object_at(b, 0, taker)["quantity"] == 70001
        for destination in (78, 0):
            rejected, _ = withdraw(b, child, 1, destination)
            assert rejected["status"] == 1085, rejected
        # The denied split used no new IID or cell. A targeted merge still fits.
        other = len(a.events)
        merged, since = withdraw(b, child, 12345, 77)
        assert merged["status"] == 0 and merged["merged"] and merged["source_retained"]
        quantity_update(b, since, split_id, 82346)
        quantity_update(a, other, child, 17654)

    subprocess.run([str(SERVER), "compact-data", "--data", str(world)], check=True)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [child] and len(b.bag) == 78 and b.bag.count(split_id) == 1
        chest_stack, bag_stack = object_at(a, 0, CHEST), object_at(b, 0, taker)
        assert (chest_stack["id"], chest_stack["quantity"], bag_stack["id"], bag_stack["quantity"]) == (
            child, 17654, split_id, 82346)
        # Use on a stackable item also merges when the pack has no empty cell.
        since, other = len(b.events), len(a.events)
        b.send("use", item=child, target="0")
        event = until(b, since, "inventory_acquired", lambda e: e["source_item"] == child)
        assert event["merged"] and not event.get("source_retained") and event["status"] == 0
        quantity_update(b, since, split_id, 100000)
        assert until(a, other, "container_state")["items"] == []
        since = len(a.events)
        a.send("use", item=child, target="0")
        until(a, since, "chat", lambda e: "no longer in this chest" in str(e))

    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [] and len(b.bag) == 78
        assert iid not in a.bag + b.bag and child not in a.bag + b.bag
        assert split_id not in a.bag and b.bag.count(split_id) == 1
        result = object_at(b, 0, taker)
        assert (result["id"], result["quantity"]) == (split_id, 100000)
    print(f"PASS: chest {child}, backpack {split_id}; full backpack rejected new slots and accepted both merges across restarts.")

    # With no free cells, Take All can still absorb two stacks on either
    # side of a non-stackable item. Verify both the mixed result and its replay.
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        contents = opened(b)
        assert opened(a) == contents == []
        sources = []
        for amount in (10000, 20000):
            mark = len(b.events)
            b.send("deposit_item", id=split_id, target=CHEST, recipient_type=0x103,
                   quantity=amount, to=len(contents), **{"from": b.bag.index(split_id)})
            event = until(b, mark, "inventory_acquired", lambda e: e["source_item"] == split_id)
            assert event["status"] == 0 and event["source_retained"]
            sources.append(event["id"])
            contents.append(event["id"])
            until(b, mark, "container_state", lambda e: e["items"] == contents)
            if amount == 10000:
                deposit_item(a, first, contents)
        assert len(set(sources + [child, split_id, iid])) == 5
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [sources[0], first, sources[1]]
        assert len(b.bag) == 78 and object_at(b, 0, taker)["quantity"] == 70000
        other = len(a.events)
        mark = bulk(b, "loot", sources, [first], detail=1085)
        absorbed = [e["source_item"] for e in b.events[mark:]
                    if e.get("event") == "inventory_acquired" and e.get("merged")]
        assert absorbed == sources, absorbed
        updates = [e["value"] for e in b.events[mark:] if e.get("event") == "quality"
                   and e.get("id") == split_id and e.get("key") == 0x106]
        assert updates == [80000, 100000], updates
        assert until(a, other, "container_state")["items"] == [first]
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [first]
        bulk(b, "loot", [], [first], detail=1085, status=1085)
        mark = len(b.events)
        b.send("use", item=first, target="0")
        until(b, mark, "inventory_acquired", lambda e: e["source_item"] == first and e["status"] == 1085)
        assert opened(b) == [first]
    subprocess.run([str(SERVER), "compact-data", "--data", str(world)], check=True)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [first]
        assert len(b.bag) == 78 and b.bag.count(split_id) == 1
        assert all(i not in a.bag + b.bag for i in [*sources, child, iid, first])
        stack = object_at(b, 0, taker)
        assert (stack["id"], stack["quantity"]) == (split_id, 100000)
    print(f"PASS: full-pack Take All absorbed {sources} into {split_id}, retained {first} across restarts.")

    # Stock Legions' two-unit pickup in drop.item.into.chest.and.pick.it.up.again.elog
    # is the Eater of Souls Token. Its DAT stack cap is 25.
    token = ("470033f5", "1f001886")
    nearly_full, incoming, three, one = [grant(owner, *token, n, 25) for n in (24, 2, 3, 1)]
    assert len({nearly_full, incoming, three, one}) == 4

    def use_item(p, item, status=0):
        start = len(p.events)
        p.send("use", item=item, target="0")
        receipt = until(p, start, "inventory_acquired", lambda e: e["source_item"] == item)
        assert receipt["status"] == status, receipt
        return receipt

    def give_filler_cell(a, b, contents):
        filler = until(b, 0, "object", lambda e: e.get("container") == b.id
                       and e.get("entity") == int(orb[0], 16) and e["id"] in b.bag)["id"]
        deposit_item(b, filler, contents)
        assert use_item(a, filler)["id"] == filler
        contents.remove(filler)
        assert opened(a) == contents

    def stack_count(p, container, item):
        return until(p, 0, "object", lambda e: e.get("container") == container and e["id"] == item)["quantity"]

    def overflow_state(login, chest_has_source, slots):
        a, b = login(player=owner), login(player=taker)
        chest = [incoming] if chest_has_source else []
        assert opened(a) == opened(b) == chest
        assert len(b.bag) == slots and b.bag.count(nearly_full) == 1 and nearly_full not in a.bag
        assert stack_count(b, taker, nearly_full) == 24
        assert incoming not in a.bag and b.bag.count(incoming) == int(not chest_has_source)
        if chest_has_source:
            assert stack_count(a, CHEST, incoming) == stack_count(b, CHEST, incoming) == 2
        else:
            assert stack_count(b, taker, incoming) == 2
        return a, b

    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [first]
        use_item(a, first)
        contents = []
        give_filler_cell(a, b, contents)
        deposit_item(a, nearly_full, contents, 24)
        use_item(b, nearly_full)
        deposit_item(a, incoming, [], 2)

    # With one unit of headroom and no free cell, both operations reject all
    # two units. Retrying after a server restart preserves the same two IIDs.
    for command in ("use", "loot"):
        with running() as login:
            a, b = overflow_state(login, True, 78)
            if command == "use":
                assert use_item(b, incoming, 1085)["slot"] == 78
            else:
                mark = bulk(b, "loot", [], [incoming], detail=1085, status=1085)
                failed = until(b, mark, "inventory_acquired", lambda e: e["source_item"] == incoming)
                assert (failed["status"], failed["slot"]) == (1085, 78)
    with running() as login:
        a, b = overflow_state(login, True, 78)
        give_filler_cell(a, b, [incoming])

    # Free one cell and repeat with the same IIDs. The whole two-unit source
    # travels into that cell. Reopen on separate server processes after each move.
    for command in ("use", "loot"):
        with running() as login:
            a, b = overflow_state(login, True, 77)
            other = len(a.events)
            if command == "use":
                receipt = use_item(b, incoming)
            else:
                mark = bulk(b, "loot", [incoming], [])
                receipt = until(b, mark, "inventory_acquired", lambda e: e["source_item"] == incoming)
            assert receipt["id"] == incoming and receipt["status"] == 0 and not receipt.get("merged")
            assert until(a, other, "container_state")["items"] == []
        with running() as login:
            a, b = overflow_state(login, False, 78)
            if command == "use":
                deposit_item(b, incoming, [], 2)

    # At capacity, skip the first nearly-full stack when the second can take
    # three. An exact fit still goes to the first stack.
    with running() as login:
        a, b = overflow_state(login, False, 78)
        deposit_item(a, three, [], 3)
        mark = bulk(b, "loot", [three], [])
        quantity_update(b, mark, incoming, 5)
        deposit_item(a, one, [], 1)
        mark = len(b.events)
        assert use_item(b, one)["merged"]
        quantity_update(b, mark, nearly_full, 25)
    with running() as login:
        a, b = login(player=owner), login(player=taker)
        assert opened(a) == opened(b) == [] and len(b.bag) == 78
        assert b.bag.count(nearly_full) == b.bag.count(incoming) == 1
        assert stack_count(b, taker, nearly_full) == 25 and stack_count(b, taker, incoming) == 5
        assert not set((nearly_full, incoming, three, one)).intersection(a.bag)
        assert three not in b.bag and one not in b.bag
    print(f"PASS: single Use and Take All preserved 24+2 with/without a free cell; "
          f"original IIDs {nearly_full}/{incoming} held 25+5 after the exact-fit and alternate-stack restarts.")


if __name__ == "__main__":
    main()
