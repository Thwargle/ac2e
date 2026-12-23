"""Evidence admission: complete observations, cross-version identity, quantities."""
import json, tempfile, unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
from import_loot_tables import convert, loot_area

def template(name, visual, ai=None):
    return dict(name=name,visual=visual,ai=ai,role='monster' if ai else 'scripted',
                props={0x4100018a:22,0x410001a6:411},signature=(1,2,3,4,5))

class LootImportTests(unittest.TestCase):
    def run_import(self, mutate=None, duplicate=False):
        source={1:template('Beetle',101,'BeetleAI'),2:template('Dagger',102)}
        target={11:template('Beetle',201,'BeetleAI'),12:template('Dagger',202)}
        corpse=dict(source_iid='corpse',corpse=True,container=None,visual=101,
                    name={'children':[{'key':1,'table':2}]},message_sha256='corpse-hash',position={'cell':0x1234002a})
        item=dict(source_iid='item',corpse=False,container='corpse',entity=2,visual=102,
                  quantity=1,message_sha256='item-hash')
        if mutate:mutate(source,target,item)
        def templates(directory):
            return SimpleNamespace(close=lambda:None),SimpleNamespace(file=SimpleNamespace(close=lambda:None)),source if directory.name=='reference' else target
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp);audit=root/'audit';audit.mkdir()
            for sha in ['a'*64]+(['b'*64] if duplicate else []):
                (audit/(sha+'.json')).write_text(json.dumps(dict(sha256=sha,objects=[corpse,item])))
            for label in ['reference','installed']:
                d=root/label;d.mkdir()
                for file in ['portal.dat','local_English.dat','cell_1.dat']:(d/file).write_bytes(b'synthetic test')
            cells=SimpleNamespace(read=lambda _:b'unchanged terrain',file=SimpleNamespace(close=lambda:None))
            with patch('import_loot_tables.Archive',return_value=cells),patch('import_loot_tables.templates',templates),patch('import_loot_tables.localized_name',lambda *_:'Beetle'):
                return convert(audit,root/'reference',root/'installed')

    def test_copied_capture_does_not_inflate_weight_and_uses_destination_visual(self):
        tables,items,report=self.run_import(duplicate=True)
        self.assertIn('0000000b\t411\t1\t0000000c',tables)
        self.assertIn('0000000c\t000000ca\tDagger',items)
        self.assertEqual(len(report['evidence']),1)
        self.assertTrue(tables.rstrip().endswith('12340000:1'))
        self.assertEqual(report['evidence'][0]['cell'],'1234002a')

    def test_area_requires_matching_outdoor_terrain_or_matching_individual_room(self):
        source={0x1234ffff:b'land',0x12340101:b'room1',0x12340102:b'room2'}
        dest={0x1234ffff:b'land',0x12340101:b'rebuilt',0x12340102:b'room2'}
        a,b=SimpleNamespace(read=source.__getitem__),SimpleNamespace(read=dest.__getitem__)
        checks={}
        for cell,area in [(0x12340015,0x12340000),(0x12340040,0x12340000),(0x12340102,0x12340102),
                          (0x12340101,None),(0x87650041,None),(0x87650001,None),(0x1234ffff,None),(None,None)]:
            self.assertEqual(loot_area(cell,a,b,checks),area)

    @patch('recover_kill_loot.DRUDGE', ())
    def test_equivalent_variants_must_match_in_both_installed_dats(self):
        from recover_kill_loot import mapping
        import struct

        def defaults(key):
            head = struct.pack('<I', 1) if key >> 24 == 0x81 else b''
            return head + struct.pack('<II', key, 42)

        source = template('Beetle', 101, 'BeetleAI')
        group = {i: template('Beetle', 201, 'BeetleAI') for i in (12, 11)}
        old = {i: template('Beetle', 201, 'OlderAI') for i in group}
        portals = [SimpleNamespace(read=defaults) for _ in range(2)]

        def match():
            return mapping({1: source}, group, old, portals)[0]

        self.assertEqual(match(), {1: (11, 12)})
        for portal in portals:
            for prefix in (0x71000000, 0x81000000):
                portal.read = lambda key: defaults(key) + (b'x' if key == prefix | 12 else b'')
                self.assertEqual(match(), {})
            portal.read = defaults
        old[12]['props'][0x4100017a] = 25
        self.assertEqual(match(), {})
        del old[12]
        self.assertEqual(match(), {})

    @patch('recover_kill_loot.DRUDGE', ())
    def test_trophy_changes_are_separate_from_equipment_and_quest_rules(self):
        from recover_kill_loot import mapping, PROFILE
        source = template('Scout', 101, 'ScoutAI')
        stock = template('Scout', 201, 'ScoutAI')
        sibling = template('Scout', 201, 'ScoutAI')
        sibling['props'][PROFILE] += 1
        source['props'].update({0x410002fc: 0x47001331, 0x410002fd: 0x3ea8f5c3})

        def match():
            return mapping({1: source}, {11: stock, 12: sibling}, {11: stock})[0]

        self.assertEqual(match(), {1: (11,)})
        stock['props'][0x4100020c] = 'Other quest'
        self.assertEqual(match(), {})
        del stock['props'][0x4100020c]
        del stock['props'][PROFILE]
        self.assertEqual(match(), {})
        del source['props'][PROFILE]
        self.assertEqual(match(), {1: (11,)})
        source['name'] = 'Different Scout'
        self.assertEqual(match(), {})

    def test_later_only_needs_unique_localization_key_and_native_properties(self):
        from recover_kill_loot import later_only, PROFILE
        row = dict(role='monster', ai=1, props={PROFILE: 42, 0x41000143: [123, 88], 0x41000173: 21})
        props = {**row['props'], 0x41000143: [123, 44]}
        stock = dict(row, props=props)
        self.assertEqual(later_only(row, {7: stock}, set()), 7)
        self.assertIsNone(later_only(row, {7: stock}, {7}))
        self.assertIsNone(later_only(row, {7: stock, 8: stock}, set()))
        for key, value in [(PROFILE, 99), (0x41000143, [99, 88]), (0x41000173, 22)]:
            wrong = dict(stock, props={**props, key: value})
            self.assertIsNone(later_only(row, {7: wrong}, set()))
        del props[0x41000143]
        self.assertIsNone(later_only(row, {7: stock}, set()))

    def test_stock_equipment_keeps_misses_and_excludes_trophies(self):
        from recover_kill_loot import stock_equipment
        source = {1: dict(name='Boots', visual=101, signature=(16, 0, 0, 16, 4))}
        stock = {7: dict(props={0x41000173: 20}), 11: dict(source[1], visual=201)}
        rows = [('first', [(1, False)]), ('second', [(1, True)])] + [('first', [])] * 8
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)/'loot.json'
            def recover(samples):
                stock_equipment({7: samples}, source, stock, {1: 11}, {11}, path)
                return json.loads(path.read_bytes())
            self.assertEqual(recover(rows[1:])['tables'], [])
            self.assertEqual(recover([('first', x) for _, x in rows])['tables'], [])
            table = recover(rows)
            self.assertEqual(table['items'], [[11, 1, 201, 101]])
            self.assertEqual(table['tables'][0]['outcomes'], [[2, [11]], [8, []]])
            stock[7]['props'][0x410002fc] = 11
            # Don't install an all-empty table over an existing loot rule.
            self.assertEqual(recover(rows), dict(items=[], tables=[]))

    def test_create_cell_cannot_impersonate_the_victim_definition(self):
        from recover_kill_loot import actor_reference, verified_actor
        # 1484455493, Sable Carenzi. Both IDs start with byte 47.
        words = [0] * 26
        words[4], words[12] = 0x1f000c83, 0x47950013
        words[23:] = [0x021f8001, 0x1169, 0x470022d5]
        source = {0x470022d5: dict(visual=words[4], base=words[24])}
        reference = actor_reference(words)
        self.assertEqual(verified_actor(reference, source), 0x470022d5)
        for key in ('base', 'visual'):
            source[0x470022d5][key] += 1
            self.assertIsNone(verified_actor(reference, source))
            source[0x470022d5][key] -= 1
        self.assertIsNone(actor_reference(words + words[23:]))
        words[23] = 0
        self.assertIsNone(actor_reference(words))

    def test_open_flag_can_precede_the_first_contents_reply(self):
        from recover_kill_loot import initial_open
        # Amethyst Gromnie Nestling in 1484273989.
        self.assertTrue(initial_open(1484273989.956489, 1484273991.115539, 1484273991.179541))
        for args in [(None, 2, 2), (1, 2, None), (2, 1, 2), (1, 3, 2), (1, 7, 7), (1, 2, 3)]:
            self.assertFalse(initial_open(*args))

    def test_one_slot_floor_needs_distinct_evidence_and_keeps_unknown_tickets(self):
        from recover_kill_loot import stock_equipment, MINIMUM, MAXIMUM, PROFILE
        props = {PROFILE: 410, MINIMUM: 1, MAXIMUM: 3, 0x41000275: 280,
                 0x41000276: 10, 0x410002f9: 1, 0x41000173: 28}
        blade = dict(name='Blade', visual=101, signature=(64, 1, 2, 64, 4))
        source = {1: blade, 2: dict(blade, name='Spear')}
        target = {7: dict(props=props), 8: dict(props=props), 11: blade, 12: source[2]}
        rows = {7: [('a', [(1, False)])], 8: [('a', [(2, False), (3, False)])]}
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)/'samples.json'
            def recover():
                stock_equipment(rows, source, target, {1:11, 2:12}, {11,12}, path, sparse={7})
                return json.loads(path.read_bytes())['tables']
            result, = recover()
            self.assertTrue(result['minimum_only'])
            self.assertEqual(result['observations'], 2)
            self.assertEqual(result['outcomes'], [[1, []], [1, [11]], [1, [12]]])
            props[MINIMUM] = 0
            self.assertFalse(recover())
            props[MINIMUM] = 1
            rows[8] = rows[7]
            self.assertFalse(recover())

    def test_sparse_stock_pool_requires_matching_profile_and_preserves_misses(self):
        from recover_kill_loot import stock_equipment, MINIMUM, MAXIMUM, PROFILE
        props = {PROFILE: 63, MINIMUM: 0, MAXIMUM: 2, 0x41000275: 215,
                 0x41000276: 7, 0x410002f9: 1, 0x41000173: 20}
        donor = {**props, 0x41000275: 225, 0x41000173: 21}
        boots = dict(name='Boots', visual=101, signature=(16, 0, 0, 16, 4))
        stock = {7: dict(props=props), 11: dict(boots, visual=201),
                 0x47003e06: dict(boots, visual=202)}
        rows = {7: [('first', [(1, False)])] * 4,
                8: [('second', [(2, False)])] * 6}
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)/'loot.json'
            def recover(other, sparse=(7,)):
                stock[8] = dict(props=other)
                preferred = {1: 11, 2: 0x47003e06}
                stock_equipment(rows, {1: boots, 2: boots}, stock, preferred,
                                set(preferred.values()), path, sparse=sparse)
                return json.loads(path.read_text())['tables']
            # The level difference is exactly offset by the quality difference.
            # A donor's Drudge-specific drop cannot transfer to this creature.
            self.assertEqual(recover(donor), [dict(entity=7, level=20,
                pooled=True, minimum_only=False, donors=[7, 8], observations=10,
                recordings=2, aliases=[], outcomes=[[4, [11]], [6, []]])])
            self.assertEqual(recover(donor, ()), [])
            for key in donor:
                with self.subTest(key=hex(key)):
                    self.assertEqual(recover({**donor, key: donor[key] + 1}), [])
                    self.assertEqual(recover({k: v for k, v in donor.items() if k != key}), [])
            rows[8] = [('first', [])] * 6
            self.assertEqual(recover(donor), [])
            rows[8] = [('second', [(1, False)] * 3)] * 6
            self.assertEqual(recover(donor), [])

    @patch('recover_kill_loot.DRUDGE', ())
    def test_kill_tables_require_one_matching_variant_and_native_profile(self):
        from recover_kill_loot import mapping, PROFILE
        ice = template('Guard', 101, 'GuardAI')
        ice['props'].update({0x4100017a: 30, 0x410002ce: 0x6f000021})
        stock = dict(ice, visual=201, props={**ice['props'], 0x410002ce: 0x6f000054})
        variant = dict(stock, props={**stock['props'], 0x4100017a: 10})
        old = template('Guard', 201, 'OlderAI')
        def match():
            return mapping({1: ice}, {11: stock, 12: variant}, {11: old})[0]
        self.assertEqual(match(), {1: (11,)})
        old['props'][PROFILE] += 1
        self.assertEqual(match(), {})
        old['props'][PROFILE] -= 1
        variant['props'][0x4100017a] = 30
        self.assertEqual(match(), {})  # Two equal stock variants.
        variant['props'][0x4100017a] = 10
        del stock['props'][0x410002ce]
        self.assertEqual(match(), {})  # Reference presence must still agree.

    @patch('recover_kill_loot.DRUDGE', ())
    def test_exact_gear_uses_unique_legions_name_and_signature(self):
        from recover_kill_loot import mapping
        source = {1: template('Ring', 101)}
        target = {11: template('Ring', 201)}
        self.assertEqual(mapping(source, {}, target)[2], {1: 11})
        target[12] = template('Ring', 202)
        self.assertEqual(mapping(source, {}, target)[2], {})
        target[12]['signature'] = (2, 3, 4, 5, 6)
        self.assertEqual(mapping(source, {}, target)[2], {1: 11})

    def test_ambiguous_item_or_wrong_capture_visual_withholds_whole_bundle(self):
        for mutate in [lambda s,t,i:t.update({13:dict(t[12])}),
                       lambda s,t,i:i.update(visual=999),
                       lambda s,t,i:t[12].update(signature=(9,9,9,9,9))]:
            self.assertEqual(self.run_import(mutate)[2]['bundles'],0)

    def test_quantity_is_preserved_or_withheld_without_silent_truncation(self):
        tables,_,report=self.run_import(lambda s,t,i:i.update(quantity=3))
        self.assertIn('0000000c,0000000c,0000000c',tables)
        self.assertEqual(len(report['evidence'][0]['items']),3)
        self.assertEqual(self.run_import(lambda s,t,i:i.update(quantity=100000))[2]['bundles'],0)
        self.assertEqual(self.run_import(lambda s,t,i:i.update(quantity=0))[2]['bundles'],0)

    def test_friendly_scripted_actor_never_receives_generic_corpse_loot(self):
        self.assertEqual(self.run_import(lambda s,t,i:t[11]['props'].update({0x4100018a:24}))[2]['bundles'],0)

if __name__=='__main__':unittest.main()
