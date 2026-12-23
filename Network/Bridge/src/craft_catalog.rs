//! Resolve the character's crafting registry against its own DAT. DIDs and
//! package IDs are local to a content revision, never a cross-server catalog.
use ac2_net::protocol::*;
use serde_json::{json,Value};
use std::{collections::BTreeMap,sync::Arc};

pub(crate) struct Catalog {
    data:Option<Arc<ac2_dat::DatDataset>>,
    strings:crate::localization::Localization,
    stock_lesson: bool,
    graphs:BTreeMap<u32,Option<PackedReference>>,
    skill_class:u32,
    table_classes:BTreeMap<String,u32>,
    success:Option<Vec<f32>>,
    level_thresholds:Option<Vec<u64>>,
}
fn heap(g:&PackedReference,id:u32)->Option<&HeapObject>{
    let i=g.ids.iter().position(|v|*v==id)?;
    match g.entries.get(i)? {PackedEntry::Heap{object,..}=>Some(object),_=>None}
}
fn root(g:&PackedReference)->Option<&HeapObject>{heap(g,*g.ids.first()?)}
fn list(g:&PackedReference,id:u32)->Option<Vec<u64>>{
    match heap(g,id)?.native.as_ref()? {NativeObject::List(l)=>Some(l.items.clone()),_=>None}
}
fn pairs(g:&PackedReference,id:u32)->Option<Vec<(u32,u32)>>{
    let NativeObject::Hash(h)=heap(g,id)?.native.as_ref()? else{return None};
    h.keys.iter().zip(&h.values).map(|(k,v)|match k{HashKey::Value(k)=>Some((*k as u32,*v as u32)),_=>None}).collect()
}
fn did(g:&PackedReference,id:u32)->Option<u32>{
    match g.entries.get(g.ids.iter().position(|v|*v==id)?)? {PackedEntry::Singleton{did,..}=>Some(*did),_=>None}
}
impl Catalog {
    pub fn load(directory:&str)->Self{
        let data=ac2_dat::DatDataset::open(ac2_dat::DatOpenOptions::for_retail_install(directory)).ok();
        let table_classes:BTreeMap<String,u32>=data.as_ref().and_then(|d|{
            let store=ac2_db::ResourceStore::new(d.clone());
            let lib=ac2_script::load_wlib(&store,ac2_core::DataId::new(ac2_script::LEGIONS_WLIB_DID)).ok()??;
            Some(lib.stream.vtables.package_names.iter().map(|(n,pid)|(String::from_utf8_lossy(n).into_owned(),*pid)).collect())
        }).unwrap_or_default();
        let skill_class=table_classes.get("CraftSkill").copied().unwrap_or(u32::MAX);
        Self{data,stock_lesson:false,strings:crate::localization::Localization::load(directory),graphs:BTreeMap::new(),skill_class,table_classes,success:None,level_thresholds:None}
    }
    pub(crate) fn server_profile(mut self, stock: bool) -> Self {
        self.stock_lesson = stock && self.strings.patched();
        self
    }
    fn graph(&mut self,id:u32)->Option<PackedReference>{
        if !self.graphs.contains_key(&id){
            let g=self.data.as_ref().and_then(|d|d.read_packed(ac2_dat::DatFileKind::Portal,id).ok().flatten())
                .and_then(|b|ac2_script::WState::unpack(&b).ok())
                .and_then(|s|PackedReference::from_bytes(&s.package_state).ok());
            self.graphs.insert(id,g);
        }
        self.graphs.get(&id)?.clone()
    }
    fn text(&self,g:&PackedReference,id:u32)->String{
        match heap(g,id).and_then(|h|h.native.as_ref()){
            Some(NativeObject::WString(s))=>s.clone(),
            Some(NativeObject::StringInfo(s))=>{
                let rendered=self.strings.event(crate::events::string(s));
                rendered["resolved"].as_str().or(rendered["literal"].as_str()).unwrap_or("").into()
            },_=>String::new()
        }
    }
    fn curve(&mut self,id:u32)->Option<Vec<u64>>{
        let g=self.graph(id)?;let h=root(&g)?;let f=&h.slots;
        // Native advancement and level mapping tables include inherited slots.
        if self.table_classes.get("AdvancementTable")==Some(&h.pkg_id) && !f.is_empty(){return list(&g,f[0])}
        if self.table_classes.get("LevelMappingTable")==Some(&h.pkg_id) && f.len()>=3 && f[0]<=10000 {
            let mut values=vec![0;f[0] as usize];values.extend(list(&g,f[2])?);return Some(values)
        }None
    }
    fn level_xp(&mut self,level:usize)->Option<(u64,u64)>{
        if self.level_thresholds.is_none() {
            let class=*self.table_classes.get("CharacterLevelTable")?;
            let g=self.graph(0x70000000 | class)?;
            let table=root(&g)?;
            let maximum=*table.slots.get(1)? as usize;
            if table.pkg_id!=class {return None}
            let rows=list(&g,*table.slots.first()?)?;
            let thresholds=rows.get(1..=maximum)?.iter().map(|row|{
                let fields=&heap(&g,(*row).try_into().ok()?)?.slots;
                Some((u64::from(*fields.get(1)?)<<32) | u64::from(*fields.first()?))
            }).collect::<Option<Vec<_>>>()?;
            self.level_thresholds=Some(thresholds);
        }
        let thresholds=self.level_thresholds.as_ref()?;
        let floor=*thresholds.get(level.checked_sub(1)?)?;
        // At the final hero level TrainingSystem uses the current threshold as the span.
        let span=match thresholds.get(level) {Some(&next)=>next.checked_sub(floor)?,None=>floor};
        Some((floor,span))
    }
    fn values(&mut self,g:&PackedReference,id:u32,constant:u32)->Option<Vec<u64>>{
        if id==u32::MAX {Some(vec![constant as u64])}else{self.curve(did(g,id)?)}
    }
    fn skill(&mut self,id:u32)->Option<Value>{
        let g=self.graph(id)?;let h=root(&g)?;let f=&h.slots;
        if h.pkg_id!=self.skill_class || f.len()!=12{return None}
        Some(json!({"id":id,"name":self.text(&g,f[2]),"description":self.text(&g,f[4]),
            "cap":f[1],"icon":f[6],"xp":self.curve(f[5])?,"limit":self.curve(f[7])?}))
    }
    fn success_table(&mut self)->Vec<f32>{
        if let Some(values)=&self.success{return values.clone()}
        let ids:Vec<_>=self.data.as_ref().map(|d|d.ids_in_range(ac2_dat::DatFileKind::Portal,0x6f000000,0x6fffffff).collect()).unwrap_or_default();
        let mut found=Vec::new();
        for id in ids {
            let Some(g)=self.graph(id) else{continue};let Some(h)=root(&g) else{continue};
            if self.table_classes.get("RecipeDifficultyTable")!=Some(&h.pkg_id) || h.slots.len()!=3 || h.slots[1]!=500 || h.slots[2] as i32 != -500 {continue}
            if let Some(values)=list(&g,h.slots[0]){
                let values:Vec<_>=values.iter().map(|v|f32::from_bits(*v as u32)).collect();
                if values.len()==1001 && values.iter().all(|v|v.is_finite() && (0.0..=100.0).contains(v)){found=values;break}
            }
        }
        self.success=Some(found.clone());found
    }
    fn outputs(&self,g:&PackedReference,reference:u32)->Vec<Value>{
        let resolve=||->Option<Vec<Value>>{
            let branch=pairs(g,reference)?.into_iter().find(|(k,_)|*k==0x40000000)?.1;
            let outcome=heap(g,branch)?;let mut result=Vec::new();
            for (bits,reference) in pairs(g,*outcome.slots.get(2)?)?{
                let group=heap(g,reference)?;
                for action in list(g,*group.slots.first()?)?{
                    let action=heap(g,action as u32)?;
                    if self.table_classes.get("ProduceRecipeAction")!=Some(&action.pkg_id){continue}
                    let item=*action.slots.get(2)?;let threshold=f32::from_bits(bits);
                    if item>>24==0x47 && threshold.is_finite(){result.push(json!({"threshold":threshold,"item":item}));}
                }
            }Some(result)
        };
        resolve().unwrap_or_default()
    }
    fn recipe(&mut self,id:u32)->Option<Value>{
        let g=self.graph(id)?;let h=root(&g)?;let f=&h.slots;
        if f.len()<37 || f[11]>>24!=0x6f || self.skill(f[11]).is_none(){return None}
        let mut ingredients=Vec::new();
        for reference in list(&g,f[7])?{
            let h=heap(&g,reference as u32)?;let v=&h.slots;
            if v.len()<19 || !(1..=16).contains(&v[0]){return None}
            let choices:Vec<_>=pairs(&g,v[6]).unwrap_or_default().into_iter().filter(|(k,v)|k==v && k>>24==0x47).map(|(k,_)|k).collect();
            ingredients.push(json!({"ordinal":v[0],"name":self.text(&g,v[1]),"choices":choices,
                "minimum":v[4],"quantities":self.values(&g,v[18],v[12])?}));
        }
        // Abstract predicates (dye targets, tools, trophies) are checked by the
        // server. An empty choices list means manual selection, not no recipe.
        let outputs=self.outputs(&g,f[5]);
        // Match the selected DAT's local recipe AND mutation package. A
        // different release can reuse an ID for an unrelated recipe.
        let kind=if matches!((id, h.pkg_id),
            (0x6f005c64, 0x368b) | (0x6f005c65, 0x368a) |
            (0x6f000ef8, 0x1b08) | (0x6f000efa, 0x1b07)) { "extract" }
            else if self.table_classes.get("DyeingRecipe")==Some(&h.pkg_id){"dye"}
            else if self.table_classes.iter().any(|(name,pid)|*pid==h.pkg_id && name.ends_with("RefiningRecipe")){"refine"}
            else if !outputs.is_empty(){"produce"}else{"native"};
        let mut name=self.text(&g,f[8]);
        // The original English table 25008d5c lacks this label. Require
        // the matching output too, since recipe IDs vary across revisions.
        if name.is_empty() && id==0x6f00603f && outputs.first().is_some_and(|o|o["item"]==0x470046edu32){
            name="Ben Ten's Tachi".into();
        }
        Some(json!({"id":id,"skill":f[11],"name":name,"description":self.text(&g,f[9]),
            "minimum":f[13],"maximum":f[21],"icon":f[4],"kind":kind,"workshop":did(&g,f[31]).unwrap_or(0),
            "difficulty":self.values(&g,f[3],f[29])?,"cost":self.values(&g,f[1],f[34])?,
            "ingredients":ingredients,"outputs":outputs}))
    }
    fn server_skill(&mut self, id:u32) -> Option<Value> {
        let local = match id {
            0x6f005bb4 if self.stock_lesson => 0x6f000691,
            0x6f005bb5 if self.stock_lesson => 0x6f000692,
            0x6f0028d7 if self.stock_lesson => 0x6f0006a0,
            0x6f002857 if self.stock_lesson => 0x6f0006a7,
            0x6f00282d if self.stock_lesson => 0x6f0006a6,
            _ => id,
        };
        let mut row = self.skill(local)?;
        row["id"] = id.into();
        Some(row)
    }
    pub fn event(&mut self,mut event:Value)->Value{
        // AC2E uses the installed stock server definitions. On a patched
        // client resolve inventory art and local ingredient choices together.
        // Keep the instance ID, slot, quantity and wire recipe ID unchanged.
        if self.stock_lesson && event["event"] == "object" {
            let pair = (event["entity"].as_u64(),event["visual"]["did"].as_u64());
            let local: Option<(u32,u32)> = match pair {
                (Some(0x470027a5),Some(0x1f000234)) => Some((0x470008da,0x1f000234)),
                (Some(0x470027a0),Some(0x1f000234)) => Some((0x470006c9,0x1f000234)),
                (Some(0x470010ff),Some(0x1f000234)) => Some((0x470006c2,0x1f000234)),
                (Some(0x470027a7),Some(0x1f000234)) => Some((0x470006cc,0x1f000234)),
                (Some(0x47003dfe),Some(0x1f001be7)) => Some((0x47000cea,0x1f000798)),
                (Some(0x47003dff),Some(0x1f001be7)) => Some((0x47000cec,0x1f000798)),
                (Some(0x47003e01),Some(0x1f001be7)) => Some((0x47000cf0,0x1f000798)),
                (Some(0x47003e06),Some(0x1f0001cf)) => Some((0x47000e6b,0x1f0001cf)),
                (Some(0x47003e07),Some(0x1f0001cf)) => Some((0x47000e6c,0x1f0001cf)),
                (Some(0x47003e08),Some(0x1f0001cf)) => Some((0x47000e6d,0x1f0001cf)),
                (Some(0x47003e09),Some(0x1f0001cf)) => Some((0x47000e6e,0x1f0001cf)),
                (Some(0x4700458b),Some(0x1f000f1c)) => Some((0x470008f2,0x1f000775)),
                (Some(0x4700458d),Some(0x1f001be8)) => Some((0x470008f0,0x1f00079c)),
                (Some(0x47004594),Some(0x1f001be7)) => Some((0x470008ef,0x1f000798)),
                (Some(0x4700458c),Some(0x1f000f1c)) => Some((0x470008f1,0x1f000775)),
                (Some(0x47004477),Some(0x1f001d8c)) => Some((0x4700090d,0x1f000b64)),
                (Some(0x47004478),Some(0x1f001d8d)) => Some((0x47000908,0x1f000b65)),
                (Some(0x47004479),Some(0x1f001d8e)) => Some((0x4700090c,0x1f000b66)),
                (Some(0x4700447a),Some(0x1f001d8f)) => Some((0x4700090b,0x1f000b67)),
                (Some(0x4700447b),Some(0x1f001d90)) => Some((0x4700090a,0x1f000b68)),
                (Some(0x4700447c),Some(0x1f001d91)) => Some((0x47000907,0x1f000b69)),
                (Some(0x4700447d),Some(0x1f001d92)) => Some((0x47000909,0x1f000b6a)),
                (Some(0x47002fa8),Some(0x1f00152c)) => Some((0x47001425,0x1f00077a)),
                (Some(0x470015b0),Some(0x1f000d9d)) => Some((0x47001423,0x1f000950)),
                (Some(0x470010a0),Some(0x1f0001cf)) => Some((0x470010b5,0x1f0001cf)),
                (Some(0x470010f4),Some(0x1f000234)) => Some((0x470006c6,0x1f000234)),
                (Some(0x47002dec),Some(0x1f000790)) => Some((0x47000cc3,0x1f00055e)),
                (Some(0x47002c6b),Some(0x1f0015a0)) => Some((0x47000ca9,0x1f00077f)),
                (Some(0x47002898),Some(0x1f000f1c)) => Some((0x470014ea,0x1f000775)),
                (Some(0x4700288c),Some(0x1f000f1c)) => Some((0x470014fe,0x1f000775)),
                (Some(0x470019da),Some(0x1f001020)) => Some((0x47000aff,0x1f0008f1)),
                (Some(0x470022ec),Some(0x1f00126d)) => Some((0x47001758,0x1f000a09)),
                (Some(0x470022f3),Some(0x1f001275)) => Some((0x47001779,0x1f000a19)),
                (Some(0x47002355),Some(0x1f000f1c)) => Some((0x47001765,0x1f000775)),
                (Some(0x470022f9),Some(0x1f001279)) => Some((0x4700176f,0x1f000a14)),
                (Some(0x470022fd),Some(0x1f00127d)) => Some((0x47001777,0x1f000a18)),
                (Some(0x470022fc),Some(0x1f00127c)) => Some((0x47001775,0x1f000a17)),
                (Some(0x470015d9),Some(0x1f000d99)) => Some((0x47000b22,0x1f000937)),
                (Some(0x470015db),Some(0x1f000d9a)) => Some((0x47000b24,0x1f000938)),
                (Some(0x470015dd),Some(0x1f000d9b)) => Some((0x47000b23,0x1f000939)),
                (Some(0x470015d4),Some(0x1f000d9c)) => Some((0x47000b25,0x1f00093a)),
                (Some(0x470015b9),Some(0x1f000d98)) => Some((0x47001337,0x1f000936)),
                (Some(0x470015e1),Some(0x1f000da5)) => Some((0x470014a7,0x1f00095b)),
                (Some(0x470015ee),Some(0x1f000da8)) => Some((0x47001b8a,0x1f000b21)),
                (Some(0x470015e2),Some(0x1f0001cf)) => Some((0x47001b8c,0x1f0001cf)),
                (Some(0x470015e3),Some(0x1f000da7)) => Some((0x47001b8f,0x1f000b23)),
                (Some(0x470015e4),Some(0x1f000da7)) => Some((0x47001b91,0x1f000b23)),
                (Some(0x4700156c),Some(0x1f000d9f)) => Some((0x4700111a,0x1f00088b)),
                (Some(0x470010a7),Some(0x1f0001cf)) => Some((0x470010af,0x1f0001cf)),
                (Some(0x470010bb),Some(0x1f0001cf)) => Some((0x470010b0,0x1f0001cf)),
                (Some(0x4700109d),Some(0x1f0001cf)) => Some((0x47000620,0x1f0001cf)),
                (Some(0x470011b8),Some(0x1f0001cf)) => Some((0x47000621,0x1f0001cf)),
                (Some(0x470015b1),Some(0x1f000da6)) => Some((0x47001b8d,0x1f000b22)),
                (Some(0x470010b9),Some(0x1f0001cf)) => Some((0x470010b7,0x1f0001cf)),
                (Some(0x470010a2),Some(0x1f0001cf)) => Some((0x470010bc,0x1f0001cf)),
                (Some(0x4700156d),Some(0x1f000da0)) => Some((0x4700111c,0x1f00088c)),
                (Some(0x470010f5),Some(0x1f000234)) => Some((0x470006c7,0x1f000234)),
                (Some(0x47002de8),Some(0x1f00158b)) => Some((0x47000cbb,0x1f000789)),
                (Some(0x470015b2),Some(0x1f000dc9)) => Some((0x47000b2a,0x1f000945)),
                (Some(0x470015b3),Some(0x1f000dc8)) => Some((0x47000b2b,0x1f000946)),
                (Some(0x470015b4),Some(0x1f000dca)) => Some((0x47000b2c,0x1f000947)),
                (Some(0x470015b5),Some(0x1f000dcb)) => Some((0x47000b2d,0x1f00094a)),
                (Some(0x470015b6),Some(0x1f000dcd)) => Some((0x47000b2e,0x1f00094b)),
                (Some(0x470015b7),Some(0x1f000dcc)) => Some((0x47000b2f,0x1f00094c)),
                (Some(0x470015b8),Some(0x1f000d9e)) => Some((0x470013fb,0x1f000944)),
                (Some(0x470010a1),Some(0x1f0001cf)) => Some((0x470010b1,0x1f0001cf)),
                (Some(0x47001400),Some(0x1f000234)) => Some((0x470006c8,0x1f000234)),
                (Some(0x470015a9),Some(0x1f000d97)) => Some((0x4700126d,0x1f000908)),
                (Some(0x470010f3),Some(0x1f000234)) => Some((0x470006c1,0x1f000234)),
                (Some(0x470015aa),Some(0x1f0004f8)) => Some((0x47000b21,0x1f000744)),
                (Some(0x4700109f),Some(0x1f0001cf)) => Some((0x470010ae,0x1f0001cf)),
                (Some(0x47000f42),Some(0x1f000e53)) => Some((0x47001ce4,0x1f000723)),
                (Some(0x47000f43),Some(0x1f000e52)) => Some((0x47001ce5,0x1f000724)),
                // Cavendo and Shoushi lessons, only when joining a stock server.
                (Some(0x47001c23),Some(0x1f0001ee)) => Some((0x47003345,0x1f0001ee)),
                (Some(0x47001744),Some(0x1f000e37)) => Some((0x47000607,0x1f000960)),
                (Some(0x47001745),Some(0x1f000e3f)) => Some((0x47000b3e,0x1f000a06)),
                (Some(0x47002f31),Some(0x1f001584)) => Some((0x47000cc7,0x1f00078a)),
                (Some(0x47000870),Some(0x1f00054e)) => Some((0x47000ccf,0x1f00068b)),
                (Some(0x4700082e),Some(0x1f000567)) => Some((0x47000cd0,0x1f00068c)),
                (Some(0x4700089c),Some(0x1f000568)) => Some((0x47000cd1,0x1f00068d)),
                (Some(0x47002fbb),Some(0x1f0001cf)) => Some((0x47000fac,0x1f0001cf)),
                (Some(0x47001a3c),Some(0x1f000fb0)) => Some((0x47003346,0x1f0010a6)),
                (Some(0x47002f8e),Some(0x1f0015a7)) => Some((0x47002edf,0x1f000f21)),
                (Some(0x47000eff),Some(0x1f00005c)) => Some((0x47000671,0x1f00005c)),
                (Some(0x470010a4),Some(0x1f0001cf)) => Some((0x47001cd3,0x1f0001cf)),
                (Some(0x4700171c),Some(0x1f000e27)) => Some((0x47000ff7,0x1f00087f)),
                (Some(0x4700171d),Some(0x1f000e28)) => Some((0x47000ff9,0x1f000880)),
                (Some(0x470010fa),Some(0x1f000234)) => Some((0x470006c3,0x1f000234)),
                (Some(0x47002ad4),Some(0x1f000234)) => Some((0x470008d2,0x1f000234)),
                (Some(0x470027a3),Some(0x1f000234)) => Some((0x470006ca,0x1f000234)),
                (Some(0x4700141f),Some(0x1f000234)) => Some((0x470006cb,0x1f000234)),
                (Some(0x470027a8),Some(0x1f000234)) => Some((0x470008d3,0x1f000234)),
                (Some(0x470010f2),Some(0x1f000234)) => Some((0x470006bc,0x1f000234)),
                (Some(0x470027a4),Some(0x1f000234)) => Some((0x470008fc,0x1f000234)),
                (Some(0x470010fe),Some(0x1f000234)) => Some((0x470006c5,0x1f000234)),
                (Some(0x47002ad5),Some(0x1f000234)) => Some((0x47000b46,0x1f000234)),
                (Some(0x470027a2),Some(0x1f000234)) => Some((0x47000906,0x1f000234)),
                (Some(0x47002de3),Some(0x1f001557)) => Some((0x47000cb3,0x1f000788)),
                (Some(0x4700462f),Some(0x1f001db1)) => Some((0x47002feb,0x1f000f6c)),
                (Some(0x47004658),Some(0x1f000d29)) => Some((0x47002fea,0x1f00045d)),
                (Some(0x470045ff),Some(0x1f0001f1)) => Some((0x470027c7,0x1f0001f1)),
                (Some(0x47004631),Some(0x1f001db2)) => Some((0x47002fe8,0x1f000f6b)),
                (Some(0x47001a98),Some(0x1f000faf)) => Some((0x47003343,0x1f0010a5)),
                (Some(0x47004646),Some(0x1f001db5)) => Some((0x47002fdf,0x1f000f68)),
                (Some(0x47002797),Some(0x1f00139e)) => Some((0x47002f4c,0x1f000f3d)),
                (Some(0x4700089a),Some(0x1f0006f9)) => Some((0x47002fd9,0x1f00075b)),
                (Some(0x470045fd),Some(0x1f0001ec)) => Some((0x470022bc,0x1f0001ec)),
                (Some(0x47004702),Some(0x1f001dcc)) => Some((0x47003275,0x1f001058)),
                (Some(0x470045d0),Some(0x1f001d9c)) => Some((0x4700327a,0x1f00105a)),
                (Some(0x47002301),Some(0x1f00050e)) => Some((0x470031d0,0x1f00101d)),
                (Some(0x470046ab),Some(0x1f001dc2)) => Some((0x47003279,0x1f000e97)),
                (Some(0x470046a9),Some(0x1f001dc2)) => Some((0x47002c2e,0x1f000e97)),
                (Some(0x470046ad),Some(0x1f001dc5)) => Some((0x47003286,0x1f001060)),
                (Some(0x470046c9),Some(0x1f000f1c)) => Some((0x47001860,0x1f000775)),
                (Some(0x470046aa),Some(0x1f001dc3)) => Some((0x4700326f,0x1f001055)),
                (Some(0x470046ac),Some(0x1f001dc4)) => Some((0x47003282,0x1f00105e)),
                (Some(0x47001aaf),Some(0x1f000ff7)) => Some((0x470031ac,0x1f00100f)),
                (Some(0x47000f92),Some(0x1f0003d5)) => Some((0x47002a27,0x1f0003d5)),
                (Some(0x4700101a),Some(0x1f0003a6)) => Some((0x470021b9,0x1f0003a6)),
                (Some(0x4700103d),Some(0x1f00061f)) => Some((0x47002889,0x1f000de1)),
                (Some(0x470045be),Some(0x1f000f1c)) => Some((0x4700060f,0x1f000775)),
                (Some(0x470045ba),Some(0x1f000f1c)) => Some((0x470014c2,0x1f000775)),
                (Some(0x47004633),Some(0x1f000f1c)) => Some((0x470014c6,0x1f000775)),
                (Some(0x470045e9),Some(0x1f00002c)) => Some((0x4700185c,0x1f00002c)),
                (Some(0x470046a3),Some(0x1f000f1c)) => Some((0x4700184c,0x1f000775)),
                (Some(0x470046a6),Some(0x1f000f1c)) => Some((0x47001852,0x1f000775)),
                (Some(0x470046a7),Some(0x1f000f1c)) => Some((0x4700185e,0x1f000775)),
                (Some(0x470046a8),Some(0x1f000f1c)) => Some((0x4700185f,0x1f000775)),
                (Some(0x470046a4),Some(0x1f001300)) => Some((0x4700184f,0x1f000a65)),
                (Some(0x470046a5),Some(0x1f001300)) => Some((0x47001851,0x1f000a65)),
                (Some(0x470045ce),Some(0x1f001d96)) => Some((0x470033ea,0x1f0010e7)),
                (Some(0x47004678),Some(0x1f001dbb)) => Some((0x470033e4,0x1f0010e4)),
                (Some(0x4700467b),Some(0x1f001dbc)) => Some((0x470033da,0x1f0010df)),
                (Some(0x4700467d),Some(0x1f000094)) => Some((0x47000f50,0x1f000094)),
                (Some(0x47004682),Some(0x1f001dbe)) => Some((0x470033de,0x1f0010e1)),
                (Some(0x47004681),Some(0x1f001dbd)) => Some((0x470033dc,0x1f0010e0)),
                (Some(0x47004698),Some(0x1f000094)) => Some((0x47000f4f,0x1f000094)),
                (Some(0x4700469b),Some(0x1f001dc0)) => Some((0x470033e2,0x1f0010e3)),
                (Some(0x47004699),Some(0x1f001dbf)) => Some((0x470033d8,0x1f0010de)),
                (Some(0x470046e0),Some(0x1f000094)) => Some((0x47000f4e,0x1f000094)),
                (Some(0x4700470d),Some(0x1f001dd7)) => Some((0x47002efb,0x1f000f2b)),
                (Some(0x4700470e),Some(0x1f0001bb)) => Some((0x47002efd,0x1f0001bb)),
                (Some(0x47004711),Some(0x1f0004a6)) => Some((0x4700341c,0x1f000d84)),
                (Some(0x4700430a),Some(0x1f001d1c)) => Some((0x47003084,0x1f000fa0)),
                (Some(0x470042f4),Some(0x1f001d13)) => Some((0x4700306e,0x1f000f96)),
                (Some(0x4700467c),Some(0x1f000f1c)) => Some((0x47001ba7,0x1f000775)),
                (Some(0x47004688),Some(0x1f000f1c)) => Some((0x47001ba6,0x1f000775)),
                (Some(0x47004687),Some(0x1f000f1c)) => Some((0x47001ba5,0x1f000775)),
                (Some(0x47001bc0),Some(0x1f00104a)) => Some((0x470017ac,0x1f000a32)),
                (Some(0x47004308),Some(0x1f001d1b)) => Some((0x47003082,0x1f000f9f)),
                (Some(0x47004637),Some(0x1f001db4)) => Some((0x470033e6,0x1f0010e5)),
                (Some(0x47004649),Some(0x1f00073a)) => Some((0x470033ec,0x1f00101e)),
                (Some(0x4700464a),Some(0x1f0001cf)) => Some((0x47001baa,0x1f0001cf)),
                (Some(0x470045cc),Some(0x1f001d95)) => Some((0x47001176,0x1f00089b)),
                (Some(0x470046e9),Some(0x1f001265)) => Some((0x47002ba3,0x1f000e79)),
                (Some(0x470046ea),Some(0x1f000099)) => Some((0x47000f4d,0x1f000099)),
                (Some(0x47004686),Some(0x1f000f1c)) => Some((0x47001ba4,0x1f000775)),
                (Some(0x470046ed),Some(0x1f001dca)) => Some((0x47001ba8,0x1f000b2c)),
                (Some(0x470046de),Some(0x1f001dc8)) => Some((0x470033e0,0x1f0010e2)),
                (Some(0x470046e1),Some(0x1f000088)) => Some((0x47000f4c,0x1f000088)),
                (Some(0x470046e2),Some(0x1f000ddf)) => Some((0x47002298,0x1f000c76)),
                (Some(0x47004685),Some(0x1f000f1c)) => Some((0x47001ba3,0x1f000775)),
                (Some(0x4700470f),Some(0x1f000f1c)) => Some((0x470011de,0x1f000775)),
                (Some(0x47004710),Some(0x1f000f1c)) => Some((0x470011dd,0x1f000775)),
                (Some(0x470045dd),Some(0x1f001d9e)) => Some((0x47003280,0x1f00105d)),
                (Some(0x47004614),Some(0x1f00106f)) => Some((0x47002da6,0x1f000eee)),
                (Some(0x4700460a),Some(0x1f000096)) => Some((0x47000f31,0x1f000096)),
                (Some(0x470045b9),Some(0x1f000f1c)) => Some((0x4700060e,0x1f000775)),
                (Some(0x470045e8),Some(0x1f001dc7)) => Some((0x47001858,0x1f000a66)),
                (Some(0x47004609),Some(0x1f0010d4)) => Some((0x47001110,0x1f000888)),
                (Some(0x470045e7),Some(0x1f0018af)) => Some((0x4700184e,0x1f0009d2)),
                (Some(0x4700453a),Some(0x1f0001ee)) => Some((0x470032cd,0x1f0001ee)),
                (Some(0x47004543),Some(0x1f0001ce)) => Some((0x470032ce,0x1f0001ce)),
                (Some(0x47004559),Some(0x1f0001ee)) => Some((0x470032d2,0x1f0001ee)),
                (Some(0x47004547),Some(0x1f0001ce)) => Some((0x470032d0,0x1f0001ce)),
                (Some(0x47004582),Some(0x1f000036)) => Some((0x470033fb,0x1f000036)),
                (Some(0x47004553),Some(0x1f000147)) => Some((0x47001903,0x1f000147)),
                (Some(0x4700455a),Some(0x1f0001ee)) => Some((0x470032d3,0x1f0001ee)),
                (Some(0x4700448b),Some(0x1f001de3)) => Some((0x470022df,0x1f000c88)),
                (Some(0x47004536),Some(0x1f0001ee)) => Some((0x470032c4,0x1f0001ee)),
                (Some(0x47004546),Some(0x1f000159)) => Some((0x470032cf,0x1f000159)),
                (Some(0x47004549),Some(0x1f000036)) => Some((0x470032d1,0x1f000036)),
                (Some(0x47004533),Some(0x1f000234)) => Some((0x470018eb,0x1f000234)),
                (Some(0x47004537),Some(0x1f000262)) => Some((0x470008d7,0x1f000262)),
                (Some(0x4700453b),Some(0x1f0001cf)) => Some((0x470008d5,0x1f0001cf)),
                (Some(0x47004544),Some(0x1f0001cf)) => Some((0x470008d6,0x1f0001cf)),
                (Some(0x47004551),Some(0x1f0001cf)) => Some((0x470008d8,0x1f0001cf)),
                (Some(0x47000f74),Some(0x1f0001cf)) => Some((0x470008d9,0x1f0001cf)),
                (Some(0x47004539),Some(0x1f000f1c)) => Some((0x47001cb1,0x1f000775)),
                (Some(0x4700454a),Some(0x1f000f1c)) => Some((0x47001caf,0x1f000775)),
                (Some(0x47004482),Some(0x1f000f1c)) => Some((0x47001cae,0x1f000775)),
                (Some(0x4700453c),Some(0x1f000f1c)) => Some((0x470018fe,0x1f000775)),
                (Some(0x47004545),Some(0x1f000f1c)) => Some((0x470018ff,0x1f000775)),
                (Some(0x47004548),Some(0x1f000f1c)) => Some((0x47001900,0x1f000775)),
                (Some(0x47004555),Some(0x1f000f1c)) => Some((0x47001901,0x1f000775)),
                (Some(0x47004556),Some(0x1f000f1c)) => Some((0x47001902,0x1f000775)),
                (Some(0x47004557),Some(0x1f000f1c)) => Some((0x47001904,0x1f000775)),
                (Some(0x47004558),Some(0x1f000f1c)) => Some((0x47001905,0x1f000775)),
                (Some(0x47004554),Some(0x1f000f1c)) => Some((0x47001906,0x1f000775)),
                // Early Osteth. Preserve the separate 410001a6 variants of the Cobalt Drudges.
                (Some(0x470016a7),Some(0x1f000df0)) => Some((0x4700239f,0x1f000ca7)),
                (Some(0x47001079),Some(0x1f0003d6)) => Some((0x47002388,0x1f0003d6)),
                (Some(0x4700128a),Some(0x1f0003d6)) => Some((0x47002372,0x1f0003d6)),
                (Some(0x47001075),Some(0x1f0003d6)) => Some((0x47002377,0x1f0003d6)),
                (Some(0x47001076),Some(0x1f0003d6)) => Some((0x47002389,0x1f0003d6)),
                (Some(0x47000f8b),Some(0x1f00061b)) => Some((0x47002af7,0x1f000e55)),
                (Some(0x47001276),Some(0x1f0003a2)) => Some((0x470021bf,0x1f0003a2)),
                (Some(0x47000fc0),Some(0x1f0004ae)) => Some((0x4700222e,0x1f000c5e)),
                (Some(0x47000f8d),Some(0x1f000033)) => Some((0x47002a5b,0x1f000033)),
                (Some(0x47000f97),Some(0x1f0004a8)) => Some((0x470029f4,0x1f000e23)),
                (Some(0x47000f98),Some(0x1f000030)) => Some((0x470029ee,0x1f000030)),
                (Some(0x47000f96),Some(0x1f0004a8)) => Some((0x470029e9,0x1f000e23)),
                (Some(0x47000fb1),Some(0x1f0003a4)) => Some((0x470025d4,0x1f0003a4)),
                // Broth of Tanacha and Mist Opal, including the five race-specific boots.
                (Some(0x47000892),Some(0x1f000505)) => Some((0x47002f43,0x1f000755)),
                (Some(0x4700109e),Some(0x1f0001cf)) => Some((0x47000608,0x1f0001cf)),
                (Some(0x47000f79),Some(0x1f0001cf)) => Some((0x47000609,0x1f0001cf)),
                (Some(0x47000f58),Some(0x1f0001cf)) => Some((0x4700060a,0x1f0001cf)),
                (Some(0x47000f55),Some(0x1f0001cf)) => Some((0x4700060b,0x1f0001cf)),
                (Some(0x47000f53),Some(0x1f0001cf)) => Some((0x4700060c,0x1f0001cf)),
                (Some(0x4700117c),Some(0x1f00002c)) => Some((0x47000606,0x1f00002c)),
                (Some(0x470012f8),Some(0x1f000cee)) => Some((0x470031c6,0x1f00075e)),
                (Some(0x470012f7),Some(0x1f000093)) => Some((0x470031c5,0x1f000093)),
                (Some(0x4700119c),Some(0x1f0001cf)) => Some((0x47000615,0x1f0001cf)),
                (Some(0x4700119b),Some(0x1f0001cf)) => Some((0x47000616,0x1f0001cf)),
                (Some(0x47001198),Some(0x1f0001cf)) => Some((0x47000617,0x1f0001cf)),
                (Some(0x47001199),Some(0x1f00059a)) => Some((0x47000618,0x1f0006b5)),
                (Some(0x4700119a),Some(0x1f0001cf)) => Some((0x47000619,0x1f0001cf)),
                (Some(0x47003822),Some(0x1f0019d4)) => Some((0x4700061a,0x1f0007a1)),
                (Some(0x470046e3),Some(0x1f000f1c)) => Some((0x4700061b,0x1f000775)),
                // Lost Wish ingredients, recipe grants and saddle products.
                (Some(0x470017fd),Some(0x1f000e71)) => Some((0x47000899,0x1f00091b)),
                (Some(0x470017fc),Some(0x1f000e70)) => Some((0x4700089a,0x1f00091a)),
                (Some(0x470017e2),Some(0x1f000e65)) => Some((0x4700089b,0x1f000909)),
                (Some(0x470017e3),Some(0x1f000e66)) => Some((0x47000806,0x1f00090a)),
                (Some(0x470017e1),Some(0x1f000ed6)) => Some((0x4700089c,0x1f000919)),
                (Some(0x470017e8),Some(0x1f000edb)) => Some((0x4700089d,0x1f00090f)),
                (Some(d @ 0x470017ed..=0x470017ef),Some(0x1f000e6b)) => Some((0x4700089e + (d - 0x470017ed) as u32,0x1f000914)),
                (Some(0x47002917),Some(0x1f000dd8)) => Some((0x470006cd,0x1f000841)),
                (Some(d),Some(v)) => {
                    // Resolve the pair, never a definition number alone across DAT editions.
                    static CACHE:std::sync::OnceLock<Vec<[u32;4]>>=std::sync::OnceLock::new();
                    CACHE.get_or_init(||{
                        let mut tables:Value=serde_json::from_str(include_str!("../../../AC2E/emulator/content/order-caches-v1.json"))
                            .expect("Order Cache tables");
                        let mut rows:Vec<[u32;4]>=serde_json::from_value(tables["items"].take()).expect("Order Cache art");
                        let mut loot:Value=serde_json::from_str(include_str!("../../../AC2E/emulator/content/kill-equipment-7230.json"))
                            .expect("7230 corpse equipment");
                        rows.extend(serde_json::from_value::<Vec<[u32;4]>>(loot["items"].take()).expect("Corpse equipment art"));
                        rows
                    }).iter().find(|r|u64::from(r[0])==d && u64::from(r[2])==v).map(|r|(r[1],r[3]))
                }
                _ => None,
            };
            if let Some((entity,visual)) = local {
                event["entity"] = entity.into();
                event["visual"]["did"] = visual.into();
            }
        }
        if event["event"]=="quality" && event["table"]==4 && event["key"]==0x12e {
            if let Some((floor,span))=event["value"].as_u64().and_then(|v|self.level_xp(v.try_into().ok()?)) {
                event["level_xp_floor"]=json!(floor.to_string());
                event["level_xp_span"]=json!(span.to_string());
            }
            return event;
        }
        if event["event"]=="status_effects" {
            if let Some(rows)=event.get_mut("effects").and_then(Value::as_array_mut) {
                for row in rows {
                    let Some(did) = row["did"].as_u64().and_then(|v| u32::try_from(v).ok()) else {continue};
                    // The 7230 server uses the later effect IDs, even when
                    // attached to an unpatched 7230 client. Preserve the wire
                    // identity and resolve the local WState for display only.
                    let local = self.strings.quest_effect(did, row);
                    let Some(g) = self.graph(local) else {continue};
                    let Some(fields)=root(&g).map(|h| &h.slots) else {continue};
                    if fields.len()<=29 {continue}
                    row["name"]=json!(self.text(&g,fields[29]));
                    row["description"]=json!(self.text(&g,fields[11]));
                    row["icon"]=json!(fields[19]);
                    row["flags"]=json!(row["flags"].as_u64().unwrap_or(0) | u64::from(fields[7]&0x800));
                }
            }
            return event;
        }
        if !matches!(event["event"].as_str(),Some("craft_registry"|"craft_skills")) {return event}
        let ids:Vec<_>=event["recipes"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|v|v as u32).collect();
        let mut recipes=Vec::new();let mut skills=BTreeMap::new();let mut missing=Vec::new();
        for id in ids {
            let local = match id {
                0x6f00603f if self.stock_lesson => 0x6f0020c8,
                0x6f002843 if self.stock_lesson => 0x6f001070, // Athame for Kybee
                0x6f005bcb if self.stock_lesson => 0x6f000e9f,
                0x6f005bcc if self.stock_lesson => 0x6f000f07,
                d @ 0x6f005bbd..=0x6f005bc0 if self.stock_lesson =>
                    [0x6f000ef2,0x6f000eee,0x6f000eec,0x6f000ef0][(d-0x6f005bbd) as usize],
                d @ 0x6f005bc4..=0x6f005bca if self.stock_lesson =>
                    [0x6f000f13,0x6f000f09,0x6f000f11,0x6f000f0f,0x6f000f0d,0x6f000f05,0x6f000f0b][(d-0x6f005bc4) as usize],
                0x6f005c64 if self.stock_lesson => 0x6f000ef8,
                0x6f005c65 if self.stock_lesson => 0x6f000efa,
                0x6f001f0e if self.stock_lesson => 0x6f0002a6,
                0x6f001fe4 if self.stock_lesson => 0x6f000531,
                0x6f002851 if self.stock_lesson => 0x6f001066,
                0x6f002855 if self.stock_lesson => 0x6f00106a,
                0x6f001f1c..=0x6f001f1d | 0x6f001f22..=0x6f001f24 if self.stock_lesson => 0x6f0002a8 + (id - 0x6f001f1c),
                0x6f001f15 if self.stock_lesson => 0x6f0002be,
                0x6f001f0f..=0x6f001f14 if self.stock_lesson => 0x6f0002c2 + (id - 0x6f001f0f),
                _ => id,
            };
            if let Some(mut r)=self.recipe(local){
            r["id"] = id.into();
            if r["kind"] == "extract" {
                // These tables have 150 entries for a spinner ending at 150.
                // AC2E clamps the last step instead of treating it as free.
                let extend = |field: &mut Value| {
                    if let Some(values) = field.as_array_mut().filter(|a| a.len() == 150) {
                        values.push(values[149].clone());
                    }
                };
                extend(&mut r["difficulty"]);
                if let Some(inputs) = r["ingredients"].as_array_mut() {
                    for input in inputs { extend(&mut input["quantities"]); }
                }
            }
            let skill = match r["skill"].as_u64().unwrap() as u32 {
                0x6f000691 if self.stock_lesson => 0x6f005bb4u32,
                0x6f000692 if self.stock_lesson => 0x6f005bb5,
                0x6f0006a0 if self.stock_lesson => 0x6f0028d7,
                0x6f0006a7 if self.stock_lesson => 0x6f002857,
                0x6f0006a6 if self.stock_lesson => 0x6f00282d,
                other => other,
            };
            r["skill"] = skill.into();
            if let Some(s)=self.server_skill(skill){skills.insert(skill,s);}
            recipes.push(r);
        }else{missing.push(id);}}
        for id in event["skills"].as_array().into_iter().flatten().filter_map(Value::as_u64){if let Some(s)=self.server_skill(id as u32){skills.insert(id as u32,s);}}
        for p in event["progress"].as_array().into_iter().flatten(){if let Some(id)=p["id"].as_u64(){if let Some(s)=self.server_skill(id as u32){skills.insert(id as u32,s);}}}
        event["catalog"]=json!(recipes);event["professions"]=json!(skills.into_values().collect::<Vec<_>>());
        event["unresolved"]=json!(missing);if event["event"]=="craft_registry"{event["success"]=json!(self.success_table());}
        event
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]
    #[ignore="Requires AC2_CRAFT_DAT, stock or Icefire"]
    fn extraction_notices_resolve_from_the_selected_dat() {
        let c=Catalog::load(&std::env::var("AC2_CRAFT_DAT").unwrap()).server_profile(true);
        for (key, expected) in [(0x8f4550fbu32,"one of"), (0x8f4554ff,"all of"), (0x8a19b545,"fail to bind")] {
            let msg=c.strings.event(json!({"event":"chat","text":{"table":0x25007a56,"key":key,"variables":[]}}));
            assert_eq!(msg["text"]["table"], if c.stock_lesson {0x25001758} else {0x25007a56});
            assert!(msg["text"]["resolved"].as_str().unwrap().contains(expected));
        }
    }
    #[test]
    #[ignore="Requires AC2_CRAFT_DAT, stock or Icefire"]
    fn stock_corpse_equipment_requires_both_definition_and_visual() {
        let mut c=Catalog::load(&std::env::var("AC2_CRAFT_DAT").unwrap()).server_profile(true);
        let data:Value=serde_json::from_str(include_str!("../../../AC2E/emulator/content/kill-equipment-7230.json")).unwrap();
        for pair in data["items"].as_array().unwrap() {
            let mut event=json!({"event":"object","id":"123","entity":pair[0],"visual":{"did":pair[2]}});
            let mapped=c.event(event.clone());
            assert_eq!(mapped["entity"],pair[usize::from(c.stock_lesson)]);
            assert_eq!(mapped["visual"]["did"],pair[2+usize::from(c.stock_lesson)]);
            assert_eq!(mapped["id"],"123");
            event["visual"]["did"]=0.into();
            assert_eq!(c.event(event.clone()),event);
        }
    }
    #[test]
    #[ignore="Requires AC2_CRAFT_DAT, stock or Icefire"]
    fn vitals_experience_resolves_level_boundaries_from_selected_dat(){
        let mut c=Catalog::load(&std::env::var("AC2_CRAFT_DAT").unwrap());
        let level=|value:u32|json!({"event":"quality","table":4,"key":0x12e,"value":value});
        assert_eq!(c.level_xp(1),Some((0,40)));
        assert_eq!(c.level_xp(2),Some((40,56)));
        let high=c.event(level(100));
        assert_eq!(high["level_xp_floor"],"2978018150324");
        assert_eq!(high["level_xp_span"],"258511070776");
        assert_eq!(c.level_xp(150),Some((146234963531265,146234963531265)));
        assert_eq!(c.event(level(151)),level(151));
    }
    #[test]
    #[ignore = "Requires AC2_CRAFT_DAT with the selected client DATs"]
    fn quest_grants_resolve_wire_aliases_for_live_and_restored_effects() {
        let mut catalog = Catalog::load(&std::env::var("AC2_CRAFT_DAT").unwrap());
        for (stock, patched, name, seconds, category) in [
            (0x6f00020bu32, 0x6f001a9fu32, "Flurry", 10800, 27),
            (0x6f000223, 0x6f001b0f, "Sound Heart", 10800, 15),
            (0x6f00022a, 0x6f001b1f, "Renewed Focus", 10800, 17),
            (0x6f000259, 0x6f001df7, "Aunmauri's Courage", 7200, 11),
            (0x6f00025a, 0x6f001df8, "Aunmauri's Speed", 7200, 103),
            (0x6f00025b, 0x6f001df9, "Aunmauri's Vengeance", 7200, 31),
            (0x6f00025c, 0x6f001dfa, "Obelisk Ward", 10800, 21),
        ] {
            let local = if catalog.strings.patched() { patched } else { stock };
            let graph = catalog.graph(local).unwrap();
            let fields = &root(&graph).unwrap().slots;
            assert_eq!(fields[34], category);
            assert_ne!(fields[19], 0);
            for did in [stock, patched] {
                for flags in [2, 0x42] {
                    for order in [None, Some(category)] {
                        let event = catalog.event(json!({"event":"status_effects","effects":[
                            {"did":did,"flags":flags,"order":order,"duration":seconds}
                        ]}));
                        let row = &event["effects"][0];
                        assert_eq!(row["did"], did);
                        assert_eq!(row["name"], name);
                        assert_eq!(row["icon"], fields[19]);
                        assert_eq!(row["flags"], flags);
                    }
                }
                for other in [
                    json!({"duration":seconds,"flags":0x800}),
                    json!({"duration":seconds,"flags":0x42,"order":category + 1}),
                    json!({"duration":30,"flags":0x42}),
                ] {
                    assert_eq!(catalog.strings.quest_effect(did, &other), did);
                }
            }
        }
        for (did, category) in [(0x700006e9, 13), (0x700009ac, 5009)] {
            let graph = catalog.graph(did).unwrap();
            assert_eq!(root(&graph).unwrap().slots[34], category);
        }
    }

    #[test]
    #[ignore="Requires AC2_CRAFT_DAT, stock or Icefire"]
    fn status_effects_use_their_selected_dat_and_preserve_instance_flags() {
        let mut c=Catalog::load(&std::env::var("AC2_CRAFT_DAT").unwrap());
        let (haste,hidden)=match c.skill_class {
            0x33af=>(0x6f00064bu32,0x6f0003b1u32),
            0x1b4e=>(0x6f002642u32,0x6f000017u32),
            pkg=>panic!("Unrecognized test DAT craft skill package {pkg:x}"),
        };
        let result=c.event(json!({"event":"status_effects","effects":[
            {"did":haste,"flags":0x200},{"did":haste,"flags":0x800},{"did":hidden,"flags":0x400},
            {"did":0x6fffffffu32,"flags":0},
        ]}));
        let rows=result["effects"].as_array().unwrap();
        assert_eq!(rows[0]["name"],"Haste");
        assert_eq!(rows[0]["description"],"Combat speed enhanced.");
        assert_eq!(rows[0]["icon"],0x41001366u32);
        assert_eq!(rows[0]["flags"],0x200);
        assert_eq!(rows[1]["flags"],0x800);
        assert_eq!(rows[2]["flags"],0xc00);
        let pkg=c.table_classes["Eff_ShardProtection"];
        let effect=c.event(json!({"event":"status_effects","effects":[{"did":0x70000000u32 | pkg,"flags":0x51}]}));
        let shard=&effect["effects"][0];
        assert!(shard["name"].as_str().is_some_and(|s|!s.is_empty()), "{shard}");
        assert!(shard["icon"].as_u64().is_some_and(|id|id!=0), "{shard}");
        assert_eq!(shard["flags"],0x51);
        assert_eq!(rows[3],json!({"did":0x6fffffffu32,"flags":0}));
    }
    #[test]#[ignore="Requires AC2_CRAFT_DAT, stock or Icefire"]
    fn tachi_recipe_keeps_wire_id_and_uses_local_ingredients(){
        let path=std::env::var("AC2_CRAFT_DAT").unwrap();
        let mut c=Catalog::load(&path).server_profile(true);
        let id=0x6f00603fu32;
        let e=c.event(json!({"event":"craft_registry","recipes":[id],"skills":[]}));
        if !c.strings.patched() && c.graph(id).is_none(){
            assert_eq!(e["catalog"],json!([])); // Legions has no Tou-Tou.
            return;
        }
        let r=&e["catalog"][0];
        let (parts,output)=if c.strings.patched(){
            ([0x1ba7,0x1ba6,0x1ba5,0x1ba3,0x1ba4],0x1ba8)
        }else{
            ([0x467c,0x4688,0x4687,0x4685,0x4686],0x46ed)
        };
        assert_eq!(r["id"],id);
        assert_eq!(r["skill"],0x6f0028d7u32);
        assert_eq!(e["professions"][0]["id"],r["skill"]);
        assert_eq!(r["name"],"Ben Ten's Tachi");
        assert_eq!(r["outputs"][0]["item"],0x47000000u32|output);
        assert_eq!(r["ingredients"].as_array().unwrap().len(),5);
        for (ingredient,item) in r["ingredients"].as_array().unwrap().iter().zip(parts){
            assert_eq!(ingredient["choices"],json!([0x47000000u32|item]));
        }
    }
    #[test]#[ignore="Requires AC2_CRAFT_DAT, stock or Icefire"]
    fn clackety_registry_preserves_rank_curves_and_half_percent_chances(){
        let path=std::env::var("AC2_CRAFT_DAT").unwrap();
        let mut c=Catalog::load(&path);
        let stock=[0x6f005c64u32,0x6f005c65];
        let local=if c.strings.patched(){[0x6f000ef8,0x6f000efa]}else{stock};
        if local==stock && c.graph(stock[0]).is_none() {
            assert!(c.graph(stock[1]).is_none());
            return; // Legions has neither lesson.
        }
        for (alias, ids) in [(false,local),(true,stock)] {
            c=c.server_profile(alias);
            let event=c.event(json!({"event":"craft_registry","recipes":ids,"skills":[]}));
            assert_eq!(event["success"][511],90.5);
            for (index, (level, difficulty)) in [(1usize,6),(20,93)].into_iter().enumerate() {
                let recipe=&event["catalog"][index];
                assert_eq!(recipe["id"],ids[index]);
                assert_eq!(recipe["kind"],"extract");
                assert_eq!(recipe["difficulty"][level],difficulty);
                assert_eq!(recipe["difficulty"][150],recipe["difficulty"][149]);
                assert!(!recipe["difficulty"][150].is_null());
            }
        }
    }
    #[test]#[ignore="Requires AC2_CRAFT_DAT, stock or Icefire"]
    fn recipes_use_selected_dat_not_foreign_ids(){
        let path=std::env::var("AC2_CRAFT_DAT").unwrap();let mut c=Catalog::load(&path);
        let ids:Vec<_>=c.data.as_ref().unwrap().ids_in_range(ac2_dat::DatFileKind::Portal,0x6f000000,0x6fffffff).collect();
        let mut count=0;let mut sample=0;
        for id in ids {if let Some(g)=c.graph(id){if root(&g).map(|r|r.pkg_id)==c.table_classes.get("Recipe").copied(){
            if let Some(r)=c.recipe(id){assert!(!r["name"].as_str().unwrap().is_empty());assert!(!r["cost"].as_array().unwrap().is_empty());count+=1;sample=id;if count>=20{break}}
        }}}
        assert!(count>=20,"Known recipes must resolve in selected data");
        let e=c.event(json!({"event":"craft_registry","recipes":[sample],"skills":[]}));
        assert_eq!(e["catalog"].as_array().unwrap().len(),1);assert_eq!(e["professions"].as_array().unwrap().len(),1);
        assert!(c.recipe(0x6f000000).is_none());
        assert_eq!(e["success"].as_array().unwrap().len(),1001);
        // Both WSLs pass Recipe member 4 to gRecipeAdaptor::SetIconDID.
        // Member 32 also points to a texture but it is unrelated to the UI.
        if c.skill_class==0x33af {
            assert_eq!(c.recipe(0x6f00524f).unwrap()["icon"],0); // Brigandine Gauntlets inherit Armor: Empyrean.
            assert_eq!(c.recipe(0x6f002a3f).unwrap()["icon"],0x41004a20u32); // Basic Gear Knight Armor Plate.
            let known:Value=serde_json::from_str(include_str!("../../../AC2E/emulator/content/professions-v1.json")).unwrap();
            for expected in known["recipes"].as_array().unwrap(){
                let id=expected["id"].as_u64().unwrap() as u32;let got=c.recipe(id).expect("AC2E granted recipe must decode");
                for field in ["name","skill","icon","minimum","maximum","cost","difficulty"]{assert_eq!(got[field],expected[field],"{id:x} {field}");}
            }
            let potion=c.recipe(0x6f001f17).unwrap();assert_eq!(potion["outputs"][0]["item"],1191188293u32);
            assert_eq!(e["success"][500],80.0);
        }else if c.skill_class==0x1b4e{
            assert_eq!(c.recipe(0x6f000282).unwrap()["icon"],0x410049a6u32); // Icefire Greaves of the Ancient Kings.
        }
        if let Ok(output)=std::env::var("AC2_CRAFT_FIXTURE") {std::fs::write(output,serde_json::to_vec_pretty(&e).unwrap()).unwrap();}
    }
}





