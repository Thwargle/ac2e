//! Bounded native crafting requests, profession registry and starter potion recipes.
//!
//! Captures: crafting.item.2.elog and crafting/ac2_craft_assembling_multiple_
//! items_into_one.elog. Native ingredient hashing is corroborated by 00460040
//! and PHashTable<unsigned_long,InstanceID>::StreamPack 004431d0. Completion
//! reaches the 7148 ingredient UI (004696a0 / 00418780). Capture build identity
//! is unknown. General DAT recipes and documented reconstruction policies live
//! in professions.rs; the caller supplies server-owned recipe authorization.
use crate::{
    dat::Dat,
    inventory::{BAG_SLOTS, Command, Inventory, Item, Location},
    inventory_request::Metadata,
    world::WorldError,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

pub const VALIDATE: u32 = 0x82060006;
pub const EXECUTE: u32 = 0x82060012;
pub const VALIDATION_REPLY: u32 = 0x82060016;
pub const COMPLETION: u32 = 0x8206001c;
pub const INITIALIZE: u32 = 0x82060019;
pub const DEFAULT_SKILLS: u32 = 0x82060034;
pub const HEALTH_RECIPE: u32 = 0x6f001f17;
pub const VIGOR_RECIPE: u32 = 0x6f001f18;
pub const CRAFT_SKILL_DID: u32 = 0x6f0028d7;
pub const MUCOR: u32 = 0x47001744;
pub const CATALYST: u32 = 0x470027a7;
/// English StringInfo 2500797e / a8607cec identifies this ingredient as Tallow.
pub const TALLOW: u32 = CATALYST;
/// Recipe ingredient package 01d4 field 12; native 01d4000c at 0xc9558
/// reads this requirement and 01d40006 compares it with item quantity 0106.
pub const TALLOW_QUANTITY: u32 = 100;
pub const HEALTH_OUTPUT: u32 = 0x47001745;
pub const VIGOR_OUTPUT: u32 = 0x47001746;
pub const MAX_INGREDIENTS: usize = 16;
pub const COOLDOWN_MS: u64 = 1000; // Explicit development policy.

/// Validate the interpreted layouts used by the native crafting panel before
/// emitting its initialization. Native 7148 PackBuffer supplies the graph;
/// these interpreted package field counts come from its WLib package metadata.
pub fn validate_wlib(bytes: &[u8]) -> Result<(), WorldError> {
    crate::ui::validate_layouts(bytes, &[(0x1d2, 7), (0x345f, 6), (0x1d9, 12)])
}

struct PanelObject {
    kind: u32,
    native: Vec<u32>,
    fields: Vec<(u32, u8)>,
}
impl PanelObject {
    fn interpreted(package: u32, fields: &[(u32, u8)]) -> Self {
        Self {
            kind: package << 16,
            native: Vec::new(),
            fields: fields.to_vec(),
        }
    }
    fn native(package: u32, words: &[u32]) -> Self {
        Self {
            kind: 0xffff0000 | package,
            native: words.to_vec(),
            fields: Vec::new(),
        }
    }
}
fn panel_graph(objects: &[PanelObject]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let word = |bytes: &mut Vec<u8>, value: u32| bytes.extend(value.to_le_bytes());
    word(&mut bytes, 5);
    word(&mut bytes, objects.len() as u32);
    for id in 1..=objects.len() {
        word(&mut bytes, id as u32);
    }
    for object in objects {
        for value in [0x44000100, 0, object.kind] {
            word(&mut bytes, value);
        }
        for value in &object.native {
            word(&mut bytes, *value);
        }
        word(&mut bytes, object.fields.len() as u32);
        for (value, _) in &object.fields {
            word(&mut bytes, *value);
        }
        for (_, tag) in &object.fields {
            bytes.push(*tag);
        }
        while bytes.len() % 4 != 0 {
            bytes.push(0);
        }
    }
    bytes
}
fn panel_skill(id:u32, p:&crate::professions::Progress) -> PanelObject {
    PanelObject::interpreted(0x345f,&[(p.earned as u32,0x82),((p.earned>>32)as u32,0xcd),(id,2),(p.available as u32,0x82),((p.available>>32)as u32,0xcd),(p.level,2)])
}
fn panel_recipe(did: u32) -> PanelObject {
    // Observed default recipe-state values: no charge/level/time overrides.
    // Three doubles use native -1.0 sentinels, not captured player timestamps.
    PanelObject::interpreted(
        0x1d9,
        &[
            (0, 2),
            (0, 0xc3),
            (0xbff00000, 0xcd),
            (0, 2),
            (0, 0xc3),
            (0xbff00000, 0xcd),
            (u32::MAX, 2),
            (did, 2),
            (0, 0xc3),
            (0xbff00000, 0xcd),
            (0, 2),
            (u32::MAX, 2),
        ],
    )
}

/// Native registry records retain per-profession level, available XP and daily XP.
pub fn initialization(authorized:bool)->Result<Vec<Vec<u8>>,WorldError>{initialization_book(authorized,&crate::professions::Book::default())}
pub fn skill_update(id:u32,book:&crate::professions::Book)->Result<Vec<u8>,WorldError>{
    crate::script::private_call(0x82060027,&panel_graph(&[panel_skill(id,&book.get(id))]))
}
pub fn learned_recipe(id:u32)->Result<Vec<u8>,WorldError>{crate::script::private_call(0x8206001b,&crate::script::integer(id))}
pub fn initialization_book(authorized:bool,book:&crate::professions::Book)->Result<Vec<Vec<u8>>,WorldError>{
    initialization_with_quests(authorized,book,&crate::quests::Book::default(),1)
}
pub fn initialization_with_quests(authorized:bool,book:&crate::professions::Book,quest:&crate::quests::Book,race:u32)->Result<Vec<Vec<u8>>,WorldError>{
    let skills:Vec<_>=crate::professions::catalog().skills.iter()
        .chain(crate::professions::drudge().skills.iter().filter(|_| crate::data_profile::unconverted_7230()))
        .filter(|_|authorized).collect();
    let now=crate::recovered_quests::now();
    let mut recipes:Vec<_>=crate::professions::catalog().recipes.iter()
        .filter(|r|authorized && quest.arwic.allowed(r.id) && quest.nature.allowed(r.id) && quest.esper.allowed(r.id,now)
            && crate::esper_camp::recipe_for_race(r.id, race))
        .map(|r| r.id).collect();
    if authorized { recipes.extend(quest.lost_wish.recipes()); recipes.extend(quest.osteth.lessons.recipes()); }
    if authorized && quest.missions.phase(crate::warder_missions::CRAG,now)==2 {
        recipes.push(crate::warder_missions::RECIPE);
    }
    if authorized && quest.windmill.map_recipe && quest.windmill.active(now) {
        recipes.push(crate::windmill::MAP_RECIPE);
    }
    let mut objects=vec![PanelObject::interpreted(0x1d2,&[(u32::MAX,1),(0,3),(0,4),(0,0x83),(0,0xcd),(2,1),(3,1)])];
    let mut sh=vec![skills.len()as u32];for(i,s)in skills.iter().enumerate(){sh.extend([s.id,4+i as u32]);}
    let mut rh=vec![recipes.len()as u32];for(i,r)in recipes.iter().enumerate(){rh.extend([*r,4+skills.len()as u32+i as u32]);}
    objects.push(PanelObject::native(0x11,&sh));objects.push(PanelObject::native(0x11,&rh));
    objects.extend(skills.iter().map(|s|panel_skill(s.id,&book.get(s.id))));
    objects.extend(recipes.iter().map(|r|panel_recipe(*r)));
    Ok(vec![crate::script::private_call(INITIALIZE,&panel_graph(&objects))?])
}

/// Asset identity and ingredient quantities come from original DAT data.
/// Tallow is provided only as an exact 100-unit bundle; the runtime stack limit
/// of 100 is bounded development policy (the DAT maximum is 1,000,000).
/// Texture icons and appearance animations are distinct assets.
#[derive(Clone, Copy, Debug)]
pub struct ItemProfile {
    pub definition: u32,
    pub visual: u32,
    pub physical: u32,
    pub appearance: u32,
    pub texture: u32,
}

pub fn profile(definition: u32) -> Option<ItemProfile> {
    let (visual, physical, appearance, texture) = match definition {
        MUCOR => (0x1f000e37, 0x4700176b, 0x20000021, 0x4100034b),
        TALLOW => (0x1f000234, 0x47000260, 0, 0x410082d6),
        HEALTH_OUTPUT => (0x1f000e3f, 0x47001773, 0x20000268, 0x41006f81),
        VIGOR_OUTPUT => (0x1f000e40, 0x47001774, 0x20000268, 0x41006f82),
        _ => return None,
    };
    Some(ItemProfile {
        definition,
        visual,
        physical,
        appearance,
        texture,
    })
}

pub fn item(definition: u32, id: u64, slot: u16) -> Result<Item, WorldError> {
    let profile = profile(definition).ok_or(WorldError::InvalidValue)?;
    if [0, u64::MAX].contains(&id) || slot >= BAG_SLOTS {
        return Err(WorldError::InvalidValue);
    }
    Ok(Item {
        roll: None,
        id,
        definition,
        visual: profile.visual,
        quantity: quantity(definition),
        stack_limit: quantity(definition),
        equipment_mask: 0,
        location: Location::Bag(slot),
    })
}

fn quantity(definition: u32) -> u32 {
    if definition == TALLOW {
        TALLOW_QUANTITY
    } else {
        1
    }
}

fn canonical_ingredient(item: &Item, expected: u32) -> bool {
    profile(expected).is_some_and(|profile| {
        item.definition == expected
            && item.visual == profile.visual
            && item.quantity > 0
            && (expected == TALLOW || (item.quantity == 1 && item.stack_limit == 1))
            && item.equipment_mask == 0
            && matches!(item.location, Location::Bag(_))
    })
}

fn has_ingredient(inventory: &Inventory, expected: u32, selected: u64) -> bool {
    let mut owned = false;
    let mut total = 0u32;
    for item in inventory.items().filter(|item| canonical_ingredient(item, expected)) {
        owned |= item.id == selected;
        total += u32::from(item.quantity);
    }
    owned && total >= u32::from(quantity(expected))
}

fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

/// Exact asset profiles, without broadening the generic qualities parser.
/// Metadata's historical `icon` member is acquisition appearance field 6,
/// not gmWeenieDesc::_icon. Tallow has no quality 103: its appearance is zero.
/// Retained stacked-Tallow acquisition messages also carry zero appearance.
pub fn metadata(portal: &mut Dat, definition: u32) -> io::Result<Metadata> {
    let invalid = || io::Error::other("unsupported native crafting item profile");
    let profile = profile(definition).ok_or_else(invalid)?;
    if definition == MUCOR {
        return crate::merchants::validate_mucor(portal);
    }
    if definition == HEALTH_OUTPUT {
        return crate::item_services::validate_potion(portal);
    }
    let (length, hash, physical_hash) = match definition {
        TALLOW => (192, 0x29beb90770d61b34, 0x673c3de26bf871af),
        VIGOR_OUTPUT => (288, 0x11b0b9d6a9196bba, 0x1e0b933e6b4054f0),
        _ => return Err(invalid()),
    };
    let descriptor = portal.read(0x81000000 | (definition & 0xffffff))?;
    let physical = portal.read(profile.physical)?;
    if descriptor.len() != length
        || fingerprint(&descriptor) != hash
        || physical.len() != 16
        || fingerprint(&physical) != physical_hash
    {
        return Err(invalid());
    }
    portal.read(definition)?;
    portal.read(profile.visual)?;
    let texture = portal.read(profile.texture)?;
    let (texture_length, texture_hash) = if definition == TALLOW {
        (3096, 0x0b09d7fb11b16f48)
    } else {
        (4120, 0x43b152d0c9a82103)
    };
    if texture.len() != texture_length || fingerprint(&texture) != texture_hash {
        return Err(invalid());
    }
    if profile.appearance != 0 {
        portal.read(profile.appearance)?;
    }
    Ok(Metadata {
        implement: None,
        icon: profile.appearance,
        physical: profile.physical,
        equipment: None,
    })
}

pub fn validate_tallow(portal: &mut Dat) -> io::Result<Metadata> {
    metadata(portal, TALLOW)
}

pub fn validate_vigor(portal: &mut Dat) -> io::Result<Metadata> {
    metadata(portal, VIGOR_OUTPUT)
}

pub fn tallow(id: u64, slot: u16) -> Item {
    Item {roll: None,
        id,
        definition: TALLOW,
        visual: 0x1f000234,
        quantity: TALLOW_QUANTITY,
        stack_limit: TALLOW_QUANTITY,
        equipment_mask: 0,
        location: Location::Bag(slot),
    }
}

pub fn output(recipe_id: u32, id: u64, slot: u16) -> Option<Item> {
    item(recipe(recipe_id)?.output, id, slot).ok()
}

#[derive(Clone, Copy, Debug)]
pub struct Recipe {
    pub id: u32,
    pub craft_skill: u32,
    pub inputs: [u32; 2],
    pub output: u32,
}
pub fn recipe(id: u32) -> Option<Recipe> {
    let output = match id {
        HEALTH_RECIPE => HEALTH_OUTPUT,
        VIGOR_RECIPE => VIGOR_OUTPUT,
        _ => return None,
    };
    Some(Recipe {
        id,
        craft_skill: CRAFT_SKILL_DID,
        inputs: [MUCOR, CATALYST],
        output,
    })
}

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}
impl Reader<'_> {
    fn word(&mut self) -> Result<u32, WorldError> {
        let value = self
            .data
            .get(self.position..self.position + 4)
            .ok_or(WorldError::Truncated)?;
        self.position += 4;
        Ok(u32::from_le_bytes(value.try_into().unwrap()))
    }
    fn expect(&mut self, value: u32) -> Result<(), WorldError> {
        if self.word()? != value {
            return Err(WorldError::InvalidValue);
        }
        Ok(())
    }
    fn integer(&mut self) -> Result<u32, WorldError> {
        self.expect(1)?;
        self.word()
    }
    fn iid_raw(&mut self) -> Result<u64, WorldError> {
        let value = u64::from(self.word()?) | (u64::from(self.word()?) << 32);
        if [0, u64::MAX].contains(&value) {
            return Err(WorldError::InvalidValue);
        }
        Ok(value)
    }
    fn iid(&mut self) -> Result<u64, WorldError> {
        self.expect(2)?;
        self.iid_raw()
    }
    fn finish(&self) -> Result<(), WorldError> {
        if self.position != self.data.len() {
            Err(WorldError::TrailingBytes)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidateRequest {
    pub spinner: u32,
    pub item: u64,
    pub ordinal: u32,
    pub recipe: u32,
}
impl ValidateRequest {
    pub fn decode(arguments: &[u8]) -> Result<Self, WorldError> {
        if arguments.len() > 36 {
            return Err(WorldError::TrailingBytes);
        }
        let mut r = Reader {
            data: arguments,
            position: 0,
        };
        let spinner = r.integer()?;
        if spinner > 1000 {
            return Err(WorldError::InvalidValue);
        }
        let value = Self {
            spinner,
            item: r.iid()?,
            ordinal: r.integer()?,
            recipe: r.integer()?,
        };
        r.finish()?;
        if !(1..=MAX_INGREDIENTS as u32).contains(&value.ordinal) || value.recipe >> 24 != 0x6f {
            return Err(WorldError::InvalidValue);
        }
        Ok(value)
    }
    pub fn allowed(&self, inventory: &Inventory, authorized: bool) -> bool {
        let Some(recipe) = recipe(self.recipe) else {
            return false;
        };
        let Some(expected) = self
            .ordinal
            .checked_sub(1)
            .and_then(|i| recipe.inputs.get(i as usize))
        else {
            return false;
        };
        authorized
            && inventory.dense_bags()
            && has_ingredient(inventory, *expected, self.item)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecuteRequest {
    pub primary: u64,
    pub ingredients: BTreeMap<u32, u64>,
    pub spinner: u32,
    pub recipe: u32,
}
impl ExecuteRequest {
    pub fn decode(arguments: &[u8]) -> Result<Self, WorldError> {
        if arguments.len() > 60 + 12 * MAX_INGREDIENTS {
            return Err(WorldError::LimitExceeded);
        }
        let mut r = Reader {
            data: arguments,
            position: 0,
        };
        // Empty map crafts have a null helper, unlike ordinary ingredient requests.
        r.expect(2)?;
        let primary = u64::from(r.word()?) | (u64::from(r.word()?) << 32);
        r.expect(5)?;
        r.expect(1)?;
        if [0, u32::MAX].contains(&r.word()?) {
            return Err(WorldError::InvalidValue);
        }
        r.expect(0x44000100)?;
        r.expect(0)?;
        r.expect(0xffff0008)?;
        let header = r.word()?;
        let count = (header & 0xffffff) as usize;
        if header >> 24 > 22 || count > MAX_INGREDIENTS {
            return Err(WorldError::LimitExceeded);
        }
        let mut ingredients = BTreeMap::new();
        let mut identities = BTreeSet::new();
        for _ in 0..count {
            let ordinal = r.word()?;
            let item = r.iid_raw()?;
            if !(1..=MAX_INGREDIENTS as u32).contains(&ordinal)
                || ingredients.insert(ordinal, item).is_some()
            {
                return Err(WorldError::InvalidValue);
            }
            identities.insert(item);
        }
        r.expect(0)?; // Native ALHash has no interpreted HeapObject fields.
        let spinner = r.integer()?;
        let recipe = r.integer()?;
        r.finish()?;
        // January 16 #42061 uses the hammer as helper, January 22 #718
        // uses Iron. The server verifies the separate helper against the bag.
        // Capture 1484948355 #107058 carries the last corpse separately from the three inputs.
        let separate_helper = (recipe == crate::warder_missions::RECIPE && count == 3) || recipe == crate::arwic_mines::RECIPE && count == 1 && ingredients.contains_key(&1);
        // 1484170269 #26083 has three real IIDs and a null helper.
        // #9088 carries a separate helper. It never supplies an ingredient.
        let lost_wish = spinner == 0 && matches!((recipe, count),
            (crate::lost_wish::ANTIDOTE, 2) | (crate::lost_wish::PATTERN, 3));
        if primary == u64::MAX || (primary == 0 && !lost_wish && !(recipe == crate::windmill::MAP_RECIPE && count == 0 && spinner == 0))
            || spinner > 1000 || recipe >> 24 != 0x6f || (count > 0 && !identities.contains(&primary) && !separate_helper && !lost_wish)
            || (identities.len()!=count && recipe!=crate::nature_gathering::RECIPE) {
            return Err(WorldError::InvalidValue);
        }
        Ok(Self {
            primary,
            ingredients,
            spinner,
            recipe,
        })
    }
    /// Resolve the selected owned ingredients and check total available quantities.
    fn require_inputs(
        &self,
        inventory: &Inventory,
        authorized: bool,
    ) -> Result<[u64; 2], WorldError> {
        let definition = recipe(self.recipe).ok_or(WorldError::InvalidValue)?;
        if !authorized
            || self.spinner != 0
            || self.ingredients.len() != 2
            || !inventory.dense_bags()
        {
            return Err(WorldError::InvalidValue);
        }
        let mut result = [0; 2];
        for (index, expected) in definition.inputs.iter().enumerate() {
            let id = *self
                .ingredients
                .get(&(index as u32 + 1))
                .ok_or(WorldError::InvalidValue)?;
            if !has_ingredient(inventory, *expected, id) {
                return Err(WorldError::InvalidValue);
            }
            result[index] = id;
        }
        if result[0] == result[1] || !result.contains(&self.primary) {
            return Err(WorldError::InvalidValue);
        }
        Ok(result)
    }

    /// Build the entire potion exchange for one journal commit. Start with the
    /// chosen Tallow stack, then draw any shortfall from other owned stacks.
    /// A partial final stack is reissued through the existing item service.
    pub(crate) fn potion_plan(&self, inventory: &Inventory, first: u64) -> io::Result<Vec<Command>> {
        let [mushroom, tallow] = self.require_inputs(inventory, true)
            .map_err(|_| io::Error::other("Crafting needs one Mucor Mushroom and 100 Tallow in your backpack."))?;
        let mut commands = vec![Command::ConsumeDense { item: mushroom }];
        let mut available: Vec<_> = inventory.items()
            .filter(|item| canonical_ingredient(item, TALLOW))
            .collect();
        available.sort_unstable_by_key(|item| (item.id != tallow, item.id));
        let mut needed = TALLOW_QUANTITY;
        let mut remainder = None;
        for item in available {
            let spent = needed.min(item.quantity);
            commands.push(Command::ConsumeStackDense { item: item.id, quantity: item.quantity });
            needed -= spent;
            if spent < item.quantity {
                let mut left = item.clone();
                left.quantity -= spent;
                remainder = Some(left);
            }
            if needed == 0 {
                break;
            }
        }
        let mut bag = inventory.clone();
        for command in &commands {
            bag = bag.apply(command).map_err(io::Error::other)?;
        }
        let insert = |bag: &Inventory| bag.free_slot().ok_or_else(|| io::Error::other("Make space in your backpack."));
        let mut output_id = first;
        if let Some(mut left) = remainder {
            left.id = first;
            left.location = Location::Bag(insert(&bag)?);
            let grant = Command::Grant(left);
            bag = bag.apply(&grant).map_err(io::Error::other)?;
            commands.push(grant);
            output_id = first.checked_add(1).ok_or_else(|| io::Error::other("Item identity exhausted."))?;
        }
        let product = output(self.recipe, output_id, insert(&bag)?)
            .ok_or_else(|| io::Error::other("That potion recipe is not enabled."))?;
        commands.push(Command::Grant(product));
        Ok(commands)
    }
}

pub fn select_inventory(
    id: u32,
    inventory: &Inventory,
    authorized: bool,
) -> Result<ExecuteRequest, WorldError> {
    let definition = recipe(id).ok_or(WorldError::InvalidValue)?;
    let mut ingredients = BTreeMap::new();
    for (index, expected) in definition.inputs.iter().enumerate() {
        let item = inventory
            .items()
            .find(|item| canonical_ingredient(item, *expected))
            .ok_or(WorldError::InvalidValue)?;
        ingredients.insert(index as u32 + 1, item.id);
    }
    let request = ExecuteRequest {
        primary: ingredients[&1],
        ingredients,
        spinner: 0,
        recipe: id,
    };
    request.require_inputs(inventory, authorized)?;
    Ok(request)
}

pub fn validation_reply(request: &ValidateRequest, accepted: bool) -> Result<Vec<u8>, WorldError> {
    let mut args = crate::script::integer(if accepted { 0 } else { 40001 });
    args.extend(crate::script::integer(request.spinner));
    args.extend(crate::script::identity(request.item));
    args.extend(crate::script::integer(request.ordinal));
    args.extend(crate::script::integer(request.recipe));
    crate::script::private_call(VALIDATION_REPLY, &args)
}

/// 40025 is observed in a failed craft completion; its precise localized error
/// meaning is unresolved. Callers must provide their own truthful chat reason.
pub fn completed(id: u32, success: bool) -> Result<Vec<u8>, WorldError> {
    if id >> 24 != 0x6f {
        return Err(WorldError::InvalidValue);
    }
    let mut args = crate::script::integer(1);
    args.extend(crate::script::integer(if success { 0 } else { 40025 }));
    args.extend(crate::script::integer(id));
    crate::script::private_call(COMPLETION, &args)
}

/// Pinned schema checks for the recovered two-ingredient potion graphs. This
/// establishes identities only; quantities, entitlement and costs stay explicit.
pub fn validate_assets(portal: &mut Dat) -> io::Result<()> {
    let invalid = || io::Error::other("unsupported native potion recipe graph");
    for (id, output) in [(HEALTH_RECIPE, HEALTH_OUTPUT), (VIGOR_RECIPE, VIGOR_OUTPUT)] {
        let data = portal.read(id)?;
        // Installed Legions differs from the retained recipe only in package
        // 01d7 field 36 (word 0x12c: 0 instead of 1). Pin both complete records;
        // inputs, quantities, output and craft skill are otherwise identical.
        let hashes = if id == HEALTH_RECIPE {
            [0xfe785ca8fcbe9b88, 0x4bf38afdcbdee5dd]
        } else {
            [0x93c3bd24e230ac1a, 0x2737e155650100af]
        };
        if data.len() != 1448 || !hashes.contains(&fingerprint(&data)) {
            return Err(invalid());
        }
        let w = |o| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
        if w(0) != id
            || w(4) != 1436
            || w(8) != 32
            || w(0x94) != 0x01d70000
            || w(0x98) != 37
            || w(0x238) != 5
            || w(0x244) != output
            || w(0xc8) != CRAFT_SKILL_DID
            || w(0x398) != 1
            || w(0x48c) != u32::from(TALLOW_QUANTITY)
        {
            return Err(invalid());
        }
        for (offset, definition) in [(0x3e4, MUCOR), (0x4d8, CATALYST)] {
            if w(offset) != 0x44000100
                || w(offset + 8) != 0xffff0001
                || w(offset + 12) != 0x02000001
                || w(offset + 16) != definition
                || w(offset + 20) != definition
                || w(offset + 24) != 0
            {
                return Err(invalid());
            }
        }
    }
    for id in [
        MUCOR,
        CATALYST,
        HEALTH_OUTPUT,
        VIGOR_OUTPUT,
        CRAFT_SKILL_DID,
    ] {
        portal.read(id)?;
    }
    if fingerprint(&portal.read(CRAFT_SKILL_DID)?) != 0xc5454bfe119ba394 {
        return Err(invalid());
    }
    let _ = crafting_levels();
    Ok(())
}

/// One rank from Pyreal_DB_Insert_CraftingData.sql.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraftRank {
    pub level: u16,
    pub curve: u32,
    pub learning_limit: u32,
    pub cxp: u32,
}

fn crafting_levels() -> &'static BTreeMap<u32, Vec<CraftRank>> {
    use std::sync::OnceLock;
    static LEVELS: OnceLock<BTreeMap<u32, Vec<CraftRank>>> = OnceLock::new();
    LEVELS.get_or_init(|| {
        let mut rows: BTreeMap<u32, Vec<CraftRank>> = BTreeMap::new();
        for line in include_str!("../content/crafting-levels.tsv").lines() {
            if line.is_empty() || line.starts_with('#') || line.starts_with("pyrealium-") {
                continue;
            }
            let mut fields = line.split('\t');
            let skill = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let level = fields.next().unwrap().parse().unwrap();
            let curve = fields.next().unwrap().parse().unwrap();
            let learning_limit = fields.next().unwrap().parse().unwrap();
            let cxp = fields.next().unwrap().parse().unwrap();
            rows.entry(skill).or_default().push(CraftRank {
                level,
                curve,
                learning_limit,
                cxp,
            });
        }
        for ranks in rows.values() {
            assert!(ranks.iter().enumerate().all(|(index, rank)| {
                rank.level == (index + 1) as u16
                    && (index == 0 || rank.curve >= ranks[index - 1].curve)
            }));
        }
        assert_eq!(rows.values().map(Vec::len).sum::<usize>(), 1750);
        rows
    })
}

/// Rank reached by `crafting_xp` on one imported crafting skill.
pub fn rank(skill: u32, crafting_xp: u64) -> Option<CraftRank> {
    let ranks = crafting_levels().get(&skill)?;
    let index = ranks.partition_point(|rank| u64::from(rank.curve) <= crafting_xp);
    ranks.get(index.saturating_sub(1)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mines_helper_is_independent_of_consumed_iron() {
        let iron = crate::inventory::ITEM_NAMESPACE + 2;
        let hammer = iron - 1;
        for helper in [hammer, iron] {
            let mut bytes = crate::script::identity(helper);
            for word in [5u32, 1, 0x17560, 0x44000100, 0, 0xffff0008, 0x02000001, 1] {
                bytes.extend(word.to_le_bytes());
            }
            bytes.extend(iron.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(crate::script::integer(0));
            bytes.extend(crate::script::integer(crate::arwic_mines::RECIPE));
            let request = ExecuteRequest::decode(&bytes).unwrap();
            assert_eq!((request.primary, request.ingredients[&1]), (helper, iron));
            bytes.truncate(bytes.len()-8);
            bytes.extend(crate::script::integer(0x6f001f17));
            assert_eq!(ExecuteRequest::decode(&bytes).is_ok(), helper == iron);
        }
    }

    #[test]
    fn shared_ingredient_wire_identity_is_only_allowed_for_garland() {
        let iid=crate::inventory::ITEM_NAMESPACE+1;
        let packet=|recipe,duplicate_ordinal| {
            let mut bytes=crate::script::identity(iid);
            for word in [5u32,1,1,0x44000100,0,0xffff0008,0x02000007] {bytes.extend(word.to_le_bytes());}
            for ordinal in 1..=7u32 {
                bytes.extend((if duplicate_ordinal {1u32} else {ordinal}).to_le_bytes());
                bytes.extend(iid.to_le_bytes());
            }
            bytes.extend(0u32.to_le_bytes());
            bytes.extend(crate::script::integer(0));bytes.extend(crate::script::integer(recipe));bytes
        };
        let request=ExecuteRequest::decode(&packet(crate::nature_gathering::RECIPE,false)).unwrap();
        assert_eq!(request.ingredients.len(),7);
        assert!(crate::nature_gathering::craft_action(&request).is_ok());
        assert!(ExecuteRequest::decode(&packet(crate::nature_gathering::RECIPE,true)).is_err());
        assert!(ExecuteRequest::decode(&packet(HEALTH_RECIPE,false)).is_err());
    }

    #[test]
    fn potions_use_selected_tallow_first_and_return_the_exact_remainder() {
        let first = crate::inventory::ITEM_NAMESPACE + 1;
        let mushroom = item(MUCOR, first, 0).unwrap();
        let mut unselected = tallow(first + 1, 1);
        unselected.quantity = 70;
        let mut selected = tallow(first + 2, 2);
        selected.quantity = 45;
        let mut only_selected = selected.clone();
        only_selected.location = Location::Bag(1);
        let bag = Inventory::default().apply(&Command::Grant(mushroom.clone())).unwrap()
            .apply(&Command::Grant(only_selected)).unwrap();
        let request = ExecuteRequest {
            primary: first,
            ingredients: BTreeMap::from([(1, first), (2, selected.id)]),
            spinner: 0, recipe: HEALTH_RECIPE,
        };
        assert!(request.potion_plan(&bag, first + 3).is_err());
        let bag = Inventory::default().apply(&Command::Grant(mushroom)).unwrap()
            .apply(&Command::Grant(unselected.clone())).unwrap()
            .apply(&Command::Grant(selected.clone())).unwrap();
        let check = ValidateRequest { spinner: 0, item: selected.id, ordinal: 2, recipe: HEALTH_RECIPE };
        assert!(check.allowed(&bag, true));
        let commands = request.potion_plan(&bag, first + 3).unwrap();
        assert!(matches!(&commands[1], Command::ConsumeStackDense { item, quantity: 45 } if *item == selected.id));
        let (next, _) = crate::player_transaction::candidate(
            &bag, &Default::default(), &commands, &[], Some(first + 3)
        ).unwrap();
        assert_eq!(next.items().map(|item| (item.id, item.definition, item.quantity)).collect::<Vec<_>>(),
            [(first + 3, TALLOW, 15), (first + 4, HEALTH_OUTPUT, 1)]);
        let mut missing_selection = request.clone();
        missing_selection.ingredients.insert(2, first + 10);
        assert!(missing_selection.potion_plan(&bag, first + 3).is_err());
    }

    #[test]
    fn imported_crafting_curves_match_the_pyreal_dump() {
        let butchery = rank(0x6f002560, 0).unwrap();
        assert_eq!(
            butchery,
            CraftRank {
                level: 1,
                curve: 0,
                learning_limit: 120,
                cxp: 2
            }
        );
        let recipes = rank(CRAFT_SKILL_DID, 0).unwrap();
        assert_eq!(recipes.level, 1);
        assert_eq!(recipes.cxp, 0);
        assert_eq!(rank(CRAFT_SKILL_DID, 10).unwrap().level, 2);
        assert_eq!(rank(0x6f005276, 0).unwrap().level, 1);
        assert!(rank(1, 0).is_none());
    }
}
