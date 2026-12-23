//! Resource trader shelves from the installed StoreTemplate graphs. AC2Hero's
//! resource guide records the three pack sizes the retail client offered.
use super::{GOLD_DEFINITION, Stock};
use crate::{
    dat::Dat,
    inventory::{Item, Location, Roll},
    professions,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Merchandise {
    pub(super) item: u32,
    pub(super) quantity: u16,
    pub(super) price: u32,
    pub(super) texture: u32,
}

impl Merchandise {
    fn definition(self) -> &'static professions::Definition {
        professions::catalog()
            .items
            .iter()
            .find(|d| d.id == self.item)
            .expect("validated resource trader merchandise")
    }

    pub(super) fn name(self) -> &'static str {
        &self.definition().name
    }

    pub(super) fn item(self, id: u64, slot: u16) -> Item {
        let d = self.definition();
        Item {
            id,
            definition: d.id,
            visual: d.visual,
            quantity: u32::from(self.quantity),
            stack_limit: d.stack,
            equipment_mask: 0,
            location: Location::Bag(slot),
            roll: crate::harvesting::tool(d.id).map(|_| Roll {
                level: 1,
                damage: 0,
                armor: 0,
                tint: 0,
                crafted: true,
                wear: 0, cache:0, magic: Default::default(),
            }),
        }
    }
}

#[derive(Deserialize)]
struct Stores {
    stores: Vec<Store>,
}
#[derive(Deserialize)]
struct Store {
    store: u32,
    vendors: Vec<u32>,
    sha256: String,
    offers: Vec<Offer>,
}
#[derive(Deserialize)]
struct Offer {
    ordinal: usize,
    item: u32,
    currency: u32,
    unit_price: f64,
}

pub(super) type Shelves = BTreeMap<u32, (u32, Vec<Stock>)>;

pub(super) fn load(portal: &mut Dat) -> io::Result<Shelves> {
    let stores: Stores = serde_json::from_str(include_str!("../content/native-store-stock.json"))?;
    // 7230 adds a zero field to each of the seven offers. All prices, currency,
    // ordinals and item references match the corresponding Legions tables.
    const STOCK_7230: [&str; 6] = [
        "a4c2cad67cdb9b4ae64316979257c7278f25853e505ac4e1c0fff1c81cb36fb0",
        "cc31fd78c110dfb7899df7f97d1accae870b51128780155aab880bd299e56260",
        "adb472aba499c59a2c05183b6b5db6d9e456f0bf24264ba340f97c9771cbac8c",
        "c542b3eb6464bae2f25fc6c1a79fe947c267095f4073bd2cdf7e2c669797ab13",
        "5909ce7e4809c42a47ac4e951b265cefa49b0e6d11c6fba49c9edbc5b44ac74e",
        "46f513df9a808c8864e41fe01c4f62a9f4ba42d474e22b485c84e5ee590d9013",
    ];
    let mut shelves = BTreeMap::new();
    for store in stores
        .stores
        .into_iter()
        .filter(|s| (0x6f003570..=0x6f003575).contains(&s.store))
    {
        let vendor = 0x47002f8e + (store.store - 0x6f003570);
        let signature = format!("{:x}", Sha256::digest(portal.read(store.store)?));
        let expected = if crate::data_profile::unconverted_7230() {
            STOCK_7230[(store.store - 0x6f003570) as usize]
        } else {
            &store.sha256
        };
        if signature != expected || store.vendors != [vendor] || store.offers.len() != 7 {
            return Err(io::Error::other(
                "unsupported resource trader store template",
            ));
        }
        let mut stock = Vec::new();
        for (ordinal, offer) in store.offers.iter().enumerate() {
            if offer.ordinal != ordinal || offer.currency != GOLD_DEFINITION {
                return Err(io::Error::other("unsupported resource trader offer"));
            }
            // Foreground texture DIDs are inherited from each item's native Icon property.
            let (texture, quantities): (u32, &[u16]) = match offer.item {
                0x47002ad4 => (0x410082f0, &[200, 1000, 5000]),
                0x470010fa => (0x410082f1, &[2, 10, 50]),
                0x470027a2 => (0x41004307, &[2, 10, 50]),
                0x470010ff => (0x41004311, &[2, 10, 50]),
                0x47002f71 | 0x47002f72 | 0x47002f74 | 0x47002f75 => (0x4100034b, &[1]),
                0x47002f73 => (0x410082d9, &[1]),
                0x47002f76 => (0x410082da, &[1]),
                _ => return Err(io::Error::other("unknown resource trader item")),
            };
            portal.read(texture)?;
            let d = professions::catalog()
                .items
                .iter()
                .find(|d| d.id == offer.item)
                .ok_or_else(|| io::Error::other("missing resource trader inventory definition"))?;
            for &quantity in quantities {
                let price = f64::from(quantity) * offer.unit_price;
                if !(1.0..=f64::from(u32::MAX)).contains(&price)
                    || price.fract() != 0.0
                    || u32::from(quantity) > d.stack
                {
                    return Err(io::Error::other("invalid resource bundle"));
                }
                stock.push(Stock::Native(Merchandise {
                    item: d.id,
                    quantity,
                    price: price as u32,
                    texture,
                }));
            }
        }
        shelves.insert(vendor, (store.store, stock));
    }
    if shelves.len() != 6 {
        return Err(io::Error::other("missing native resource trader"));
    }
    Ok(shelves)
}
