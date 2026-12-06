//! Magic, RPG, Pipez, Industrial Foregoing, Supplementaries (remaining 5),
//! Chipped, and Twilight Forest Uncrafting menus.

use super::{
    ae2_machines::{contains, recessed_panel},
    equipment_menus::{own_slot_id, own_slot_index},
};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    scoreboard::{comp_text, tag_to_json},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, unpack_block_pos},
    ids::play::clientbound::MERCHANT_OFFERS,
    item::{Stack, decode_slot_767},
    packets::play::{Clientbound, NetOffer},
    translation::p767,
};
use horizon_world::nbt::Tag;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

type ReloadEntries = BTreeMap<String, (String, Tag)>;

#[derive(Clone, Debug)]
struct L2Filter {
    priorities: Vec<i32>,
    selection: i64,
    order: i32,
}

fn l2_present(r: &mut Reader) -> Result<()> {
    if r.u8()?==1 {Ok(())} else {Err(Error::new("unsupported L2serial object marker"))}
}

impl L2Filter {
    fn read(r: &mut Reader) -> Result<Self> {
        l2_present(r)?;
        l2_present(r)?;
        let count=r.count(4096)?;
        let priorities=(0..count).map(|_|r.varint()).collect::<Result<Vec<_>>>()?;
        l2_present(r)?;let selection=r.i64()?;
        l2_present(r)?;let order=r.i32()?;
        Ok(Self{priorities,selection,order})
    }

    fn write(&self, w: &mut Writer) {
        w.u8(1);w.u8(1);w.varint(self.priorities.len() as i32);
        for priority in &self.priorities {w.varint(*priority);}
        w.u8(1);w.i64(self.selection);w.u8(1);w.i32(self.order);
    }
}

#[derive(Clone, Debug, Default)]
pub(in crate::game) struct RegistryGlobals {
    staging: BTreeMap<String, (usize, ReloadEntries)>,
    live: BTreeMap<String, Arc<ReloadEntries>>,
    revision: u64,
    category_overrides: Arc<BTreeMap<String,String>>,
    l2_filters: Option<Arc<[L2Filter;4]>>,
}

impl RegistryGlobals {
    pub(in crate::game) fn payload(&mut self, channel: &str, bytes: &[u8]) -> Result<bool> {
        if channel=="l2core:playercaptoclient" {
            if bytes.len()>262144 {return Err(Error::new("oversized L2 capability sync"));}
            let mut r=Reader::new(bytes);l2_present(&mut r)?;
            if !r.string(32767)?.is_empty() {return Ok(false);}
            l2_present(&mut r)?;let action=r.string(64)?;
            l2_present(&mut r)?;let holder=r.string(32767)?;
            if action!="CLIENT" || holder!="l2artifacts:filter" {return Ok(false);}
            l2_present(&mut r)?;let data=r.byte_array(262144)?;
            l2_present(&mut r)?;let _player=r.string(64)?;finish(&r)?;
            let mut r=Reader::new(&data);l2_present(&mut r)?;l2_present(&mut r)?;
            let filters=[L2Filter::read(&mut r)?,L2Filter::read(&mut r)?,L2Filter::read(&mut r)?,L2Filter::read(&mut r)?];finish(&r)?;
            self.l2_filters=Some(Arc::new(filters));self.revision=self.revision.wrapping_add(1);
            return Ok(true);
        }
        if channel=="neoforge:registry_data_map_sync" {
            if bytes.len()>8*1024*1024 {return Err(Error::new("oversized data map sync"));}
            let mut r=Reader::new(bytes);let registry=r.string(32767)?;let count=r.count(4096)?;
            let mut overrides=BTreeMap::new();let mut seen=false;
            for _ in 0..count {
                let map=r.string(32767)?;let count=r.count(65536)?;
                let target=registry=="minecraft:item"&&map=="apotheosis:loot_category_overrides";
                seen|=target;
                for _ in 0..count {
                    let item=r.string(32767)?;let json=r.string(32767)?;
                    if target {
                        let category: String=serde_json::from_str(&json).map_err(|_|Error::new("invalid loot category data map JSON"))?;
                        if !valid_resource(&item)||!valid_resource(&category) {return Err(Error::new("invalid loot category data map key"));}
                        overrides.insert(item,category);
                    }
                }
            }
            finish(&r)?;
            if seen {self.category_overrides=Arc::new(overrides);self.revision=self.revision.wrapping_add(1);}
            return Ok(true);
        }
        if !matches!(channel,"placebo:reload_sync_start"|"placebo:reload_sync_content"|"placebo:reload_sync_end") { return Ok(false); }
        if bytes.len()>262144 { return Err(Error::new("oversized Placebo registry payload")); }
        let mut r=Reader::new(bytes);
        let path=r.string(if channel=="placebo:reload_sync_content" {50} else {32767})?;
        if !matches!(path.as_str(),"affixes"|"gems"|"rarities") { return Ok(false); }
        match channel {
            "placebo:reload_sync_start" => { finish(&r)?;self.staging.insert(path,(0,BTreeMap::new())); }
            "placebo:reload_sync_content" => {
                let key=r.string(32767)?;let subtype=r.string(32767)?;let tag=r.nbt()?;finish(&r)?;
                if !valid_resource(&key)||!valid_resource(&subtype) { return Err(Error::new("invalid Placebo registry key")); }
                let Some((size,entries))=self.staging.get_mut(&path) else { return Err(Error::new("Placebo content outside reload")); };
                if entries.len()>=4096 || size.saturating_add(bytes.len())>16*1024*1024 { return Err(Error::new("Placebo registry limit exceeded")); }
                *size+=bytes.len();entries.insert(key,(subtype,tag));
            }
            _ => {
                finish(&r)?;
                let Some((_,entries))=self.staging.remove(&path) else { return Err(Error::new("Placebo end outside reload")); };
                self.live.insert(path,Arc::new(entries));self.revision=self.revision.wrapping_add(1);
            }
        }
        Ok(true)
    }

    pub(in crate::game) fn revision(&self) -> u64 { self.revision }
    pub(in crate::game) fn item_category(&self, item: &str) -> Option<&str> {self.category_overrides.get(item).map(String::as_str)}
}

pub(super) const APOTHEOSIS_REROLL_CHANNEL: &str = "apotheosis:reroll_result";
pub(super) const APOTHIC_STATS_CHANNEL: &str = "apothic_enchanting:stats";
pub(super) const APOTHIC_CLUE_CHANNEL: &str = "apothic_enchanting:clue";
pub(super) const APOTHIC_INFO_CHANNEL: &str = "apothic_enchanting:enchantment_info";
pub(super) const SOLS_MILESTONE_CHANNEL: &str = "solsrelicsystem:milestone_upgrade";
pub(super) const SOLS_CORE_PREVIEW_CHANNEL: &str = "solsrelicsystem:aster_core_preview";
pub(super) const SOLS_REROLL_PREVIEW_CHANNEL: &str = "solsrelicsystem:dust_reroll_preview";
pub(super) const SOLS_REROLL_RESULT_CHANNEL: &str = "solsrelicsystem:dust_reroll_result";
pub(super) const SOLS_RECYCLE_PREVIEW_CHANNEL: &str = "solsrelicsystem:recycle_preview";
pub(super) const SOLS_ASCENSION_PREVIEW_CHANNEL: &str =
    "solsrelicsystem:resonance_ascension_preview";
pub(super) const SOLS_ASCENSION_RESULT_CHANNEL: &str = "solsrelicsystem:resonance_ascension_result";
pub(super) const SOLS_PHANTOM_SYNC_CHANNEL: &str = "solsrelicsystem:phantom_slot_sync";
pub(super) const SOLS_CONFIG_SYNC_CHANNEL: &str = "solsrelicsystem:relic_config_sync";
pub(super) const SUPP_CONTROL_CANNON_CHANNEL: &str = "supplementaries:s2c_control_cannon";
pub(super) const SUPP_SYNC_CANNON_CHANNEL: &str = "supplementaries:sync_cannon";
pub(super) const SUPP_SYNC_TRADES_CHANNEL: &str = "supplementaries:s2c_sync_trades";
pub(super) const IF_CONVEYOR_SYNC_CHANNEL: &str =
    "industrialforegoing:conveyor_splitting_sync_entity";
pub(super) const IF_TRANSPORTER_SYNC_CHANNEL: &str = "industrialforegoing:transporter_sync";
pub(super) const TF_SYNC_UNCRAFTING_CHANNEL: &str = "twilightforest:sync_uncrafting_config";

const PLACEBO_BUTTON_CLICK_CHANNEL: &str = "placebo:button_click";
const PIPEZ_CYCLE_DIST_CHANNEL: &str = "pipez:cycle_distribution";
const PIPEZ_CYCLE_FILTER_CHANNEL: &str = "pipez:cycle_filter_mode";
const PIPEZ_CYCLE_REDSTONE_CHANNEL: &str = "pipez:cycle_redstone_mode";
const PIPEZ_OPEN_EXTRACT_CHANNEL: &str = "pipez:open_extract";
const MAHOU_SWITCH_CHANNEL: &str = "mahoutsukai:mystic_code_switch_packet";
const SUPP_SET_TRAPPED_CHANNEL: &str = "supplementaries:c2s_set_trapped_present";
const SUPP_SELECT_TRADE_CHANNEL: &str = "supplementaries:c2s_select_merchant_trade";
const TF_SWITCH_UNCRAFTING_CHANNEL: &str = "twilightforest:switch_uncrafting_operation";
const IF_CONVEYOR_BTN_CHANNEL: &str = "industrialforegoing:conveyor_button_interact";
const IF_TRANSPORTER_BTN_CHANNEL: &str = "industrialforegoing:transporter_button_interact";
const IRONS_SELECT_SPELL_CHANNEL: &str = "irons_spellbooks:scroll_forge_select_spell";
// NoneSpell: ResourceLocation("irons_spellbooks", "none").
const IRONS_NONE_SPELL: &str = "irons_spellbooks:none";
const RAVEN_STATS_CHANNEL: &str = "apothic_enchanting:set_raven_stats";
// RavenEnchantmentScreen.mouseClicked: isHovering(59, 72 | 82 | 92, 110, 11) for eterna,
// quanta and arcana. AbstractContainerScreen.isHovering widens each bar by one pixel per side,
// so the bars overlap and the first one in that order wins.
const RAVEN_SLIDERS: [[f32; 4]; 3] = [
    [58.0, 71.0, 112.0, 13.0],
    [58.0, 81.0, 112.0, 13.0],
    [58.0, 91.0, 112.0, 13.0],
];
const VISIBLE_TRADES: usize = 7;
const TRADE_PREV: [f32; 4] = [8.0, 144.0, 40.0, 14.0];
const TRADE_NEXT: [f32; 4] = [52.0, 144.0, 40.0, 14.0];

#[derive(Clone, Debug, Default)]
struct PipeFilter {
    id: u128,
    item: String,
    metadata: Option<Tag>,
    exact: bool,
    destination: Option<(i64, i32)>,
    invert: bool,
}

impl PipeFilter {
    fn read(r: &mut Reader) -> Result<Self> {
        let id = r.uuid()?;
        let item = if r.bool()? {
            let single = r.bool()?;
            let name = r.string(1024)?;
            if single { name } else { format!("#{name}") }
        } else {
            String::new()
        };
        let metadata = if r.bool()? { Some(r.nbt()?) } else { None };
        let exact = r.bool()?;
        let destination = if r.bool()? {
            let pos = r.i64()?;
            let side = r.varint()?;
            if !(0..6).contains(&side) {
                return Err(Error::new("invalid Pipez destination side"));
            }
            Some((pos, side))
        } else {
            None
        };
        let invert = r.bool()?;
        Ok(Self {
            id,
            item,
            metadata,
            exact,
            destination,
            invert,
        })
    }

    fn to_tag(&self) -> Option<Tag> {
        let mut fields = vec![
            (
                "ID",
                Tag::IntArray((0..4).map(|i| (self.id >> (96 - i * 32)) as i32).collect()),
            ),
            ("ExactMetadata", Tag::Byte(i8::from(self.exact))),
            ("Invert", Tag::Byte(i8::from(self.invert))),
        ];
        if !self.item.is_empty() {
            let (kind, name) = match self.item.strip_prefix('#') {
                Some(name) => ("TAG", name),
                None => ("SINGLE", self.item.as_str()),
            };
            if !valid_resource(name) {
                return None;
            }
            fields.push((
                "Tag",
                Tag::compound([
                    ("type", Tag::String(kind.into())),
                    ("tag", Tag::String(name.into())),
                ]),
            ));
        }
        if let Some(tag) = &self.metadata {
            fields.push(("Metadata", tag.clone()));
        }
        if let Some((raw, dir)) = self.destination {
            fields.push((
                "Destination",
                Tag::compound([
                    ("position", Tag::IntArray(unpack_block_pos(raw).to_vec())),
                    (
                        "direction",
                        Tag::String(
                            (*["down", "up", "north", "south", "west", "east"]
                                .get(dir as usize)?)
                            .into(),
                        ),
                    ),
                ]),
            ));
        }
        Some(Tag::compound(fields))
    }
}

fn valid_resource(value: &str) -> bool {
    let Some((namespace, path)) = value.split_once(':') else {
        return false;
    };
    !namespace.is_empty()
        && !path.is_empty()
        && namespace
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
        && path
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-/".contains(&b))
}

fn registry_name(value: &str) -> String {
    if value.contains(':') {value.into()} else {format!("apotheosis:{value}")}
}

fn named_list(tag: &Tag, field: &str) -> Option<Vec<String>> {
    let Tag::List(values)=tag.get(field)? else {return None;};
    values.iter().map(|value|match value {Tag::String(s)=>Some(registry_name(&s.to_string_lossy())),_=>None}).collect()
}

fn affix_applies(kind: &str, tag: &Tag, category: &str, rarity: &str) -> Option<bool> {
    let kind=kind.strip_prefix("apotheosis:")?;
    let category=registry_name(category);let rarity=registry_name(rarity);
    let has_values=|tag:&Tag|->Option<bool>{let Tag::Compound(values)=tag.get("values")? else {return None;};Some(values.keys().any(|key|registry_name(&key.to_string_lossy())==rarity))};
    let has_rarity=||->Option<bool>{Some(named_list(tag,"rarities")?.contains(&rarity))};
    let category_list=|field:&str,empty_all:bool|->Option<bool>{let values=named_list(tag,field)?;Some((empty_all&&values.is_empty())||values.contains(&category))};
    let ranged=matches!(category.as_str(),"apotheosis:bow"|"apotheosis:trident");
    let melee=matches!(category.as_str(),"apotheosis:melee_weapon"|"apotheosis:trident");
    let breaker=category=="apotheosis:breaker";
    Some(match kind {
        "attribute"|"damage_reduction"|"enchantment" => category!="apotheosis:none"&&category_list("categories",true)?&&has_values(tag)?,
        "multi_attr" => {
            let Tag::List(modifiers)=tag.get("modifiers")? else {return None;};
            category!="apotheosis:none"&&category_list("categories",true)?&&modifiers.first().map(&has_values).unwrap_or(Some(false))?
        }
        "mob_effect"=>category_list("types",true)?&&has_values(tag)?,
        "attribute_toggle"=>category=="apotheosis:boots"&&has_rarity()?,
        "magical"=>ranged&&has_rarity()?,
        "retreating"=>category=="apotheosis:shield"&&has_rarity()?,
        "telepathic"=>(ranged||melee||breaker)&&has_rarity()?,
        "catalyzing"|"psychic"=>category=="apotheosis:shield"&&has_values(tag)?,
        "cleaving"=>melee&&has_values(tag)?,
        "enlightened"=>breaker&&has_values(tag)?,
        "spectral"=>ranged&&has_values(tag)?,
        "executing"|"festive"|"omnetic"|"radial"|"thunderstruck"=>category_list("categories",false)?&&has_values(tag)?,
        "stoneforming"=>category_list("categories",false)?,
        _=>return None,
    })
}

#[derive(Clone, Debug, Default)]
struct UncraftConfig {
    costs: [f64; 2],
    flags: [bool; 4],
    recipes: Vec<String>,
    recipe_whitelist: bool,
    namespaces: Vec<String>,
    namespace_whitelist: bool,
}

#[derive(Clone, Debug)]
struct SolsPreview {
    channel: &'static str,
    lines: Vec<String>,
    pity_count: usize,
    pity_pending: bool,
    success: bool,
}

#[derive(Clone, Debug)]
struct Trade {
    items: [Option<Stack>; 3],
    out_of_stock: bool,
}

impl From<NetOffer> for Trade {
    fn from(offer: NetOffer) -> Self {
        Self {
            items: [
                Some(offer.cost_a.into()),
                offer.cost_b.map(Into::into),
                Some(offer.result),
            ],
            out_of_stock: offer.out_of_stock,
        }
    }
}

pub(super) const IDS: [&str; 29] = [
    "apotheosis:salvage",
    "apotheosis:gem_cutting",
    "apotheosis:augmenting",
    "apotheosis:gem_case",
    "apothic_enchanting:enchanting_table",
    "apothic_enchanting:raven_enchanting_table",
    "apothic_enchanting:library",
    "irons_spellbooks:inscription_table_menu",
    "irons_spellbooks:scroll_forge_menu",
    "irons_lib:transmog_menu",
    "l2artifacts:filtered",
    "l2artifacts:recycle",
    "l2artifacts:upgrade",
    "l2artifacts:dissolve",
    "l2artifacts:augment",
    "l2artifacts:shape",
    "solsrelicsystem:aster_table",
    "mahoutsukai:mystic_code_inventory",
    "supplementaries:present",
    "supplementaries:trapped_present",
    "supplementaries:notice_board",
    "supplementaries:cannon",
    "supplementaries:red_merchant",
    "pipez:extract",
    "pipez:filter",
    "industrialforegoing:conveyor",
    "industrialforegoing:transporter",
    "chipped:workbench",
    "twilightforest:uncrafting",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Variant {
    ApothSalvage,
    ApothGemCutting,
    ApothAugmenting,
    ApothGemCase,
    ApothEnchanting,
    ApothRavenEnchanting,
    ApothLibrary,
    IronsInscription,
    IronsScrollForge,
    IronsTransmog,
    L2Filtered,
    L2Recycle,
    L2Upgrade,
    L2Dissolve,
    L2Augment,
    L2Shape,
    SolsAsterTable,
    MahouMysticCode,
    SuppPresent,
    SuppTrappedPresent,
    SuppNoticeBoard,
    SuppCannon,
    SuppRedMerchant,
    PipezExtract,
    PipezFilter,
    IfConveyor,
    IfTransporter,
    ChippedWorkbench,
    TfUncrafting,
}

impl Variant {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "apotheosis:salvage" => Self::ApothSalvage,
            "apotheosis:gem_cutting" => Self::ApothGemCutting,
            "apotheosis:augmenting" => Self::ApothAugmenting,
            "apotheosis:gem_case" => Self::ApothGemCase,
            "apothic_enchanting:enchanting_table" => Self::ApothEnchanting,
            "apothic_enchanting:raven_enchanting_table" => Self::ApothRavenEnchanting,
            "apothic_enchanting:library" => Self::ApothLibrary,
            "irons_spellbooks:inscription_table_menu" => Self::IronsInscription,
            "irons_spellbooks:scroll_forge_menu" => Self::IronsScrollForge,
            "irons_lib:transmog_menu" => Self::IronsTransmog,
            "l2artifacts:filtered" => Self::L2Filtered,
            "l2artifacts:recycle" => Self::L2Recycle,
            "l2artifacts:upgrade" => Self::L2Upgrade,
            "l2artifacts:dissolve" => Self::L2Dissolve,
            "l2artifacts:augment" => Self::L2Augment,
            "l2artifacts:shape" => Self::L2Shape,
            "solsrelicsystem:aster_table" => Self::SolsAsterTable,
            "mahoutsukai:mystic_code_inventory" => Self::MahouMysticCode,
            "supplementaries:present" => Self::SuppPresent,
            "supplementaries:trapped_present" => Self::SuppTrappedPresent,
            "supplementaries:notice_board" => Self::SuppNoticeBoard,
            "supplementaries:cannon" => Self::SuppCannon,
            "supplementaries:red_merchant" => Self::SuppRedMerchant,
            "pipez:extract" => Self::PipezExtract,
            "pipez:filter" => Self::PipezFilter,
            "industrialforegoing:conveyor" => Self::IfConveyor,
            "industrialforegoing:transporter" => Self::IfTransporter,
            "chipped:workbench" => Self::ChippedWorkbench,
            "twilightforest:uncrafting" => Self::TfUncrafting,
            _ => return None,
        })
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::ApothSalvage => "apotheosis:salvage",
            Self::ApothGemCutting => "apotheosis:gem_cutting",
            Self::ApothAugmenting => "apotheosis:augmenting",
            Self::ApothGemCase => "apotheosis:gem_case",
            Self::ApothEnchanting => "apothic_enchanting:enchanting_table",
            Self::ApothRavenEnchanting => "apothic_enchanting:raven_enchanting_table",
            Self::ApothLibrary => "apothic_enchanting:library",
            Self::IronsInscription => "irons_spellbooks:inscription_table_menu",
            Self::IronsScrollForge => "irons_spellbooks:scroll_forge_menu",
            Self::IronsTransmog => "irons_lib:transmog_menu",
            Self::L2Filtered => "l2artifacts:filtered",
            Self::L2Recycle => "l2artifacts:recycle",
            Self::L2Upgrade => "l2artifacts:upgrade",
            Self::L2Dissolve => "l2artifacts:dissolve",
            Self::L2Augment => "l2artifacts:augment",
            Self::L2Shape => "l2artifacts:shape",
            Self::SolsAsterTable => "solsrelicsystem:aster_table",
            Self::MahouMysticCode => "mahoutsukai:mystic_code_inventory",
            Self::SuppPresent => "supplementaries:present",
            Self::SuppTrappedPresent => "supplementaries:trapped_present",
            Self::SuppNoticeBoard => "supplementaries:notice_board",
            Self::SuppCannon => "supplementaries:cannon",
            Self::SuppRedMerchant => "supplementaries:red_merchant",
            Self::PipezExtract => "pipez:extract",
            Self::PipezFilter => "pipez:filter",
            Self::IfConveyor => "industrialforegoing:conveyor",
            Self::IfTransporter => "industrialforegoing:transporter",
            Self::ChippedWorkbench => "chipped:workbench",
            Self::TfUncrafting => "twilightforest:uncrafting",
        }
    }

    pub(super) fn base_own_slots(self) -> usize {
        match self {
            Self::ApothSalvage => 18,
            Self::ApothGemCutting => 4,
            Self::ApothAugmenting => 2,
            Self::ApothGemCase => 14,
            Self::ApothEnchanting | Self::ApothRavenEnchanting => 2,
            Self::ApothLibrary => 3,
            Self::IronsInscription => 3,
            Self::IronsScrollForge => 4,
            Self::IronsTransmog => 1,
            Self::L2Filtered | Self::L2Dissolve => 38,
            Self::L2Recycle => 37,
            Self::L2Upgrade => 1,
            Self::L2Augment => 4,
            Self::L2Shape => 15,
            Self::SolsAsterTable => 2,
            Self::MahouMysticCode => 3,
            Self::SuppPresent | Self::SuppTrappedPresent | Self::SuppNoticeBoard => 1,
            Self::SuppCannon => 2,
            Self::SuppRedMerchant => 3,
            Self::PipezExtract => 1,
            Self::PipezFilter | Self::IfConveyor | Self::IfTransporter | Self::ChippedWorkbench => {
                0
            }
            Self::TfUncrafting => 20,
        }
    }

    fn player_before_own(self) -> bool {
        matches!(
            self,
            Self::IronsInscription
                | Self::IronsScrollForge
                | Self::IronsTransmog
                | Self::L2Filtered
                | Self::L2Recycle
                | Self::L2Upgrade
                | Self::L2Dissolve
                | Self::L2Augment
                | Self::L2Shape
                | Self::IfConveyor
                | Self::IfTransporter
        )
    }

    fn hotbar_first(self) -> bool {
        matches!(self, Self::IfConveyor | Self::IfTransporter)
    }

    pub(super) fn has_armor(self) -> bool {
        matches!(self, Self::IronsTransmog | Self::SolsAsterTable)
    }

    pub(super) fn has_offhand(self) -> bool {
        matches!(self, Self::SolsAsterTable)
    }

    pub(super) fn size(self) -> (f32, f32) {
        match self {
            Self::ApothSalvage => (176.0, 174.0),
            Self::ApothGemCutting => (176.0, 180.0),
            Self::ApothAugmenting => (360.0, 222.0),
            Self::ApothGemCase | Self::ApothLibrary => (360.0, 230.0),
            Self::SuppNoticeBoard => (360.0, 240.0),
            Self::MahouMysticCode => (176.0, 133.0),
            Self::L2Filtered | Self::L2Recycle | Self::L2Dissolve | Self::L2Shape => (210.0, 220.0),
            Self::SuppRedMerchant => (276.0, 166.0),
            Self::SuppCannon => (336.0, 200.0),
            Self::SolsAsterTable => (360.0, 272.0),
            Self::IronsInscription | Self::IronsScrollForge | Self::IronsTransmog => (360.0, 240.0),
            Self::ApothEnchanting => (360.0, 240.0),
            // ApothEnchantmentScreen sets imageHeight 197; the player rows sit at 115 and 173.
            Self::ApothRavenEnchanting => (360.0, 197.0),
            // l2core BaseContainerScreen: imageHeight comes from the 220-high menu_layout.
            Self::L2Upgrade | Self::L2Augment => (176.0, 220.0),
            Self::IfConveyor | Self::IfTransporter => (360.0, 240.0),
            Self::PipezExtract => (360.0, 240.0),
            Self::PipezFilter => (360.0, 222.0),
            Self::ChippedWorkbench => (360.0, 256.0),
            _ => (176.0, 166.0),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    Ignored,
    Consumed,
    Send(&'static str, Vec<u8>),
    Button(i32),
    /// Prefix and suffix surround a server-era optional ItemStack codec.
    SendStack(&'static str, Vec<u8>, Option<Stack>, Vec<u8>),
}

#[derive(Clone, Debug)]
pub(super) struct State {
    pub(super) variant: Variant,
    own_slots: usize,
    pos_raw: Option<i64>,
    pos: Option<[i32; 3]>,
    target_entity: Option<i32>,
    pipez_index: i32,
    facing: i32,
    chest_idx: i32,
    data: Vec<i32>,
    raven_stats: [i32; 3],
    preview_label: Option<String>,
    trades: Vec<Trade>,
    trade_offset: usize,
    selected_trade: Option<usize>,
    candidates: Vec<(i32, String, Option<Stack>)>,
    candidate_offset: usize,
    selected_candidate: Option<i32>,
    details: Vec<String>,
    detail_offset: usize,
    enchanting_stats: Option<Value>,
    clues: [Vec<(i32, i32)>; 3],
    clues_complete: [bool; 3],
    enchantment_info: Vec<Value>,
    reroll_affix: Option<String>,
    pipe_filter: Option<PipeFilter>,
    edit_focus: Option<usize>,
    edit_text: [String; 3],
    uncraft_config: UncraftConfig,
    sols_preview: Option<SolsPreview>,
    sols_pity: [i32; 2],
    phantom: [Option<Stack>; 2],
    phantom_active: [bool; 2],
    phantom_locked: bool,
    phantom_lock_seconds: i32,
    phantom_enabled: bool,
    sols_config: Option<Value>,
    cannon_rotation: [f32; 4],
    cannon_power: u8,
    cannon_user: Option<u128>,
    machine_sync: Option<Tag>,
    chipped_input: Option<usize>,
    candidate_source: String,
    machine_kind: String,
    machine_filter_slot: Option<i32>,
    pipe_filters: Vec<PipeFilter>,
    selected_filter: Option<usize>,
    pipe_modes: [u8; 3],
    pipe_types: &'static [&'static str],
    notice_pages: Vec<String>,
    notice_page: usize,
    notice_line: usize,
    cannon_released: bool,
    forge_closed: bool,
    gem_ids: Vec<String>,
    affixes_validated: bool,
    raw_affixes: Vec<(String,f32)>,
    registry_revision: u64,
    affix_registry: Arc<ReloadEntries>,
    rarity_registry: Arc<ReloadEntries>,
    augment_category: Option<String>,
    augment_rarity: Option<String>,
    l2_filters: Option<[L2Filter;4]>,
    l2_group: usize,
    l2_offset: usize,
}

impl State {
    pub(super) fn set_registry_globals(&mut self, globals: &RegistryGlobals) {
        if self.registry_revision==globals.revision { return; }
        self.registry_revision=globals.revision;
        self.affix_registry=globals.live.get("affixes").cloned().unwrap_or_default();
        self.rarity_registry=globals.live.get("rarities").cloned().unwrap_or_default();
        self.l2_filters=globals.l2_filters.as_ref().map(|filters|(**filters).clone());
        self.validate_affixes();
    }

    pub(super) fn set_augment_context(&mut self, category: Option<&str>, rarity: Option<&str>) {
        if self.augment_category.as_deref()==category && self.augment_rarity.as_deref()==rarity { return; }
        self.augment_category=category.map(str::to_owned);self.augment_rarity=rarity.map(str::to_owned);
        self.validate_affixes();
    }

    fn validate_affixes(&mut self) {
        if self.variant!=Variant::ApothAugmenting {return;}
        self.affixes_validated=false;
        let (Some(category),Some(rarity))=(&self.augment_category,&self.augment_rarity) else {return;};
        if !self.rarity_registry.contains_key(rarity) {return;}
        let mut valid=Vec::new();
        for (id,level) in &self.raw_affixes {
            let Some((kind,data))=self.affix_registry.get(id) else {continue;};
            let Some(applies)=affix_applies(kind,data,category,rarity) else {return;};
            if applies {valid.push((id.clone(),*level));}
        }
        self.set_valid_affixes(valid);
    }
    pub(super) fn set_notice_pages(&mut self, pages: Vec<String>) {
        if self.variant != Variant::SuppNoticeBoard || self.notice_pages == pages {
            return;
        }
        self.notice_pages = pages.into_iter().take(1024).collect();
        self.notice_page = 0;
        self.notice_line = 0;
    }

    fn notice_lines(&self) -> Vec<String> {
        let Some(page) = self.notice_pages.get(self.notice_page) else {
            return Vec::new();
        };
        page.split('\n')
            .flat_map(|line| {
                let chars: Vec<char> = line.chars().collect();
                if chars.is_empty() {
                    vec![String::new()]
                } else {
                    chars
                        .chunks(27)
                        .map(|chunk| chunk.iter().collect())
                        .collect()
                }
            })
            .collect()
    }

    pub(super) fn set_affixes_component(&mut self, bytes: &[u8]) -> Result<()> {
        if self.variant != Variant::ApothAugmenting {
            return Ok(());
        }
        let mut r = Reader::new(bytes);
        let count = r.count(4096)?;
        let mut affixes = Vec::with_capacity(count);
        for _ in 0..count {
            let id = r.string(32767)?;
            if !valid_resource(&id) {
                return Err(Error::new("invalid affix resource"));
            }
            let level = finite_f32(&mut r)?;
            affixes.push((id, level));
        }
        finish(&r)?;
        // ResourceLocation.compareTo orders by path, then namespace.
        self.raw_affixes=affixes.clone();
        self.set_valid_affixes(affixes);
        self.affixes_validated = false;
        self.validate_affixes();
        Ok(())
    }

    pub(super) fn set_valid_affixes(&mut self, mut affixes: Vec<(String, f32)>) {
        affixes.sort_by(|a, b| {
            let (an, ap) = a.0.split_once(':').unwrap();
            let (bn, bp) = b.0.split_once(':').unwrap();
            (ap, an).cmp(&(bp, bn))
        });
        self.set_candidates(
            affixes
                .into_iter()
                .enumerate()
                .map(|(i, (id, level))| (i as i32, format!("{id} {level:.2}"), None))
                .collect(),
        );
        self.affixes_validated = true;
    }

    pub(super) fn set_library_tag(&mut self, tag: &Tag, enchantments: &[(i32, String)]) {
        if self.variant != Variant::ApothLibrary {
            return;
        }
        let mut rows = Vec::new();
        if let Some(Tag::Compound(points)) = tag.get("points") {
            for (name, value) in points {
                let Tag::Int(points) = value else {
                    continue;
                };
                if *points <= 0 {
                    continue;
                }
                let name = name.to_string_lossy();
                let Some((id, _)) = enchantments.iter().find(|(_, key)| *key == name) else {
                    continue;
                };
                let level = match tag.get("levels").and_then(|levels| levels.get(&name)) {
                    Some(Tag::Int(n)) => *n,
                    _ => 1,
                };
                rows.push((*id, format!("{name} {points}p max {level}"), None));
            }
        }
        self.set_candidates(rows);
    }

    pub(super) fn set_gem_catalogue(&mut self, mut ids: Vec<String>) {
        if self.variant != Variant::ApothGemCase {
            return;
        }
        ids.retain(|id| valid_resource(id));
        ids.sort();
        ids.dedup();
        ids.truncate(65536);
        let selected = self
            .selected_candidate
            .and_then(|id| self.gem_ids.get(id as usize))
            .cloned();
        self.set_candidates(
            ids.iter()
                .enumerate()
                .map(|(i, id)| (i as i32, id.clone(), None))
                .collect(),
        );
        self.selected_candidate = selected
            .and_then(|selected| ids.iter().position(|id| *id == selected))
            .map(|i| i as i32);
        self.gem_ids = ids;
    }

    pub(super) fn set_gem_tag(&mut self, tag: &Tag) {
        if self.variant != Variant::ApothGemCase {
            return;
        }
        let Some(Tag::Compound(gems)) = tag.get("gems") else {
            self.set_gem_catalogue(Vec::new());
            return;
        };
        let ids=gems.iter().filter(|(_,value)|matches!(value,Tag::Compound(counts) if counts.values().any(|v|matches!(v,Tag::Int(n) if *n>0))))
            .map(|(key,_)|key.to_string_lossy()).collect();
        self.set_gem_catalogue(ids);
    }

    pub(super) fn close_action(&mut self) -> Action {
        if self.variant == Variant::IronsScrollForge {
            // ScrollForgeScreen.onClose: setSelectedSpell(SpellRegistry.none()).
            if self.forge_closed {
                return Action::Ignored;
            }
            let Some(pos) = self.pos else {
                return Action::Ignored;
            };
            self.forge_closed = true;
            return Action::Send(
                IRONS_SELECT_SPELL_CHANNEL,
                scroll_forge_select(pos, IRONS_NONE_SPELL),
            );
        }
        if self.variant != Variant::SuppCannon || self.cannon_released {
            return Action::Ignored;
        }
        self.cannon_released = true;
        self.cannon_packet_flags(false, true)
    }

    pub(super) fn context_target(&self) -> Option<[i32; 3]> {
        self.pos
    }

    fn enchanting(&self) -> bool {
        matches!(
            self.variant,
            Variant::ApothEnchanting | Variant::ApothRavenEnchanting
        )
    }

    pub(super) fn focused(&self) -> bool {
        self.edit_focus.is_some()
    }

    pub(super) fn selected_player_slot(&self) -> Option<usize> {
        self.chipped_input
    }

    pub(super) fn candidate_source_changed(&mut self, source: &str) -> bool {
        if self.candidate_source == source {
            return false;
        }
        self.candidate_source = source.to_owned();
        self.set_candidates(Vec::new());
        self.candidate_offset = 0;
        true
    }

    pub(super) fn pipez_components(
        &mut self,
        block: &str,
        components: &[(String, Vec<u8>)],
        has_mekanism: bool,
    ) -> Result<()> {
        if self.variant != Variant::PipezExtract {
            return Ok(());
        }
        let types = pipe_types_for_block(block, has_mekanism);
        let index = if self.pipez_index == -1 {
            types
                .iter()
                .position(|name| {
                    // An absent component has the source default IGNORED redstone mode.
                    components
                        .iter()
                        .find(|(id, _)| id.as_str() == *name)
                        .and_then(|(_, bytes)| bytes.get(1))
                        .copied()
                        .unwrap_or(0)
                        != 3
                })
                .unwrap_or(0)
        } else {
            usize::try_from(self.pipez_index).unwrap_or(usize::MAX)
        };
        let Some(name) = types.get(index) else {
            self.pipe_types = &[];
            self.pipe_filters.clear();
            self.selected_filter = None;
            return Ok(());
        };
        let data = components
            .iter()
            .find(|(id, _)| id.as_str() == *name)
            .map(|(_, bytes)| bytes.as_slice());
        self.set_pipez_data(
            data.unwrap_or(if *name == "pipez:energy" {
                &[0, 0, 2]
            } else {
                &[0, 0, 2, 0]
            }),
            *name != "pipez:energy",
        )?;
        self.pipe_types = types;
        self.pipez_index = index as i32;
        Ok(())
    }

    pub(super) fn set_pipez_data(&mut self, bytes: &[u8], has_filters: bool) -> Result<()> {
        if self.variant != Variant::PipezExtract {
            return Ok(());
        }
        let mut r = Reader::new(bytes);
        let modes = [r.u8()?, r.u8()?, r.u8()?];
        if modes[0] > 1 || modes[1] > 3 || modes[2] > 3 {
            return Err(Error::new("invalid Pipez mode ordinal"));
        }
        let count = if has_filters { r.count(4096)? } else { 0 };
        let filters = (0..count)
            .map(|_| PipeFilter::read(&mut r))
            .collect::<Result<Vec<_>>>()?;
        finish(&r)?;
        self.pipe_modes = modes;
        self.pipe_filters = filters;
        self.selected_filter = self
            .selected_filter
            .filter(|i| *i < self.pipe_filters.len());
        self.details = vec![format!(
            "Filter {} Redstone {} Dist {}",
            modes[0], modes[1], modes[2]
        )];
        Ok(())
    }

    pub(super) fn set_machine_tag(&mut self, tag: &Tag) {
        let Some(direction) =
            ["down", "up", "north", "south", "west", "east"].get(self.facing as usize)
        else {
            return;
        };
        let collection = if self.variant == Variant::IfConveyor {
            "Upgrades"
        } else if self.variant == Variant::IfTransporter {
            "Transporters"
        } else {
            return;
        };
        let Some(upgrade) = tag.get(collection).and_then(|tag| tag.get(direction)) else {
            self.machine_kind.clear();
            return;
        };
        let Some(Tag::String(factory)) = upgrade.get("factory") else {
            return;
        };
        let factory = factory.to_string_lossy();
        self.machine_kind = match factory.as_str() {
            "industrialforegoing:conveyor_splitting_upgrade" => "splitting",
            "industrialforegoing:conveyor_extraction_upgrade" => "extraction",
            "industrialforegoing:conveyor_insertion_upgrade" => "insertion",
            "industrialforegoing:conveyor_detection_upgrade" => "detector",
            "industrialforegoing:conveyor_bouncing_upgrade" => "bouncing",
            "industrialforegoing:conveyor_blinking_upgrade" => "blinking",
            "industrialforegoing:conveyor_dropping_upgrade" => "dropping",
            "industrialforegoing:item_transporter_type" => "item",
            "industrialforegoing:fluid_transporter_type" => "fluid",
            "industrialforegoing:world_transporter_type" => "world",
            _ => "",
        }
        .into();
        self.machine_sync = upgrade.get("customNBT").cloned();
        self.details = vec![self.machine_kind.clone()];
        if let Some(Tag::Compound(values)) = &self.machine_sync {
            for (key, value) in values.iter().take(12) {
                self.details
                    .push(format!("{}: {}", key.to_string_lossy(), tag_to_json(value)));
            }
        }
    }

    fn machine_packet(&self, id: i32, tag: &Tag) -> Action {
        let Some(pos) = self.pos_raw else {
            return Action::Ignored;
        };
        let mut w = Writer::new();
        w.i64(pos);
        if self.variant == Variant::IfTransporter {
            // TransporterButtonInteractMessage is a Titanium Message: its int fields buttonId
            // and facing go through CompoundSerializableDataHandler as VarInt.
            w.varint(id);
            w.varint(self.facing);
            w.nbt(tag);
            return Action::Send(IF_TRANSPORTER_BTN_CHANNEL, w.data);
        }
        w.i32(id);
        w.i32(self.facing);
        w.nbt(tag);
        Action::Send(IF_CONVEYOR_BTN_CHANNEL, w.data)
    }

    fn sols_response(&mut self, action: &str) -> Action {
        let Some(preview) = &self.sols_preview else {
            return Action::Consumed;
        };
        let mut w = Writer::new();
        let confirmed = matches!(action, "confirm" | "keep");
        let channel = match preview.channel {
            SOLS_CORE_PREVIEW_CHANNEL if matches!(action, "confirm" | "cancel") => {
                "solsrelicsystem:aster_core_confirm_response"
            }
            SOLS_RECYCLE_PREVIEW_CHANNEL if matches!(action, "confirm" | "cancel") => {
                "solsrelicsystem:recycle_confirm_response"
            }
            SOLS_ASCENSION_PREVIEW_CHANNEL if matches!(action, "confirm" | "cancel") => {
                "solsrelicsystem:resonance_ascension_confirm"
            }
            SOLS_REROLL_PREVIEW_CHANNEL if matches!(action, "confirm" | "cancel") => {
                w.bool(confirmed);
                if confirmed
                    && preview.pity_pending
                    && (self.sols_pity[0] < 0
                        || self.sols_pity[1] < 0
                        || self.sols_pity[0] == self.sols_pity[1])
                {
                    return Action::Consumed;
                }
                w.i32(self.sols_pity[0]);
                w.i32(self.sols_pity[1]);
                self.sols_preview = None;
                return Action::Send("solsrelicsystem:dust_reroll_confirm", w.data);
            }
            SOLS_REROLL_RESULT_CHANNEL
                if preview.success && matches!(action, "keep" | "revert") =>
            {
                "solsrelicsystem:dust_reroll_choice"
            }
            _ => return Action::Consumed,
        };
        w.bool(confirmed);
        self.sols_preview = None;
        Action::Send(channel, w.data)
    }

    pub(super) fn set_candidates(&mut self, candidates: Vec<(i32, String, Option<Stack>)>) {
        self.candidates = candidates.into_iter().take(65536).collect();
        self.candidate_offset = self
            .candidate_offset
            .min(self.candidates.len().saturating_sub(6));
        self.selected_candidate = self.selected_candidate.filter(|id| {
            self.candidates
                .iter()
                .any(|(candidate, _, _)| candidate == id)
        });
    }

    pub(super) fn push_text(&mut self, text: &str) -> Action {
        let Some(focus) = self.edit_focus else {
            return Action::Ignored;
        };
        let target = &mut self.edit_text[focus];
        let limit = if focus == 1 { 8192 } else { 1024 };
        for ch in text.chars().filter(|c| !c.is_control()) {
            if target.len() + ch.len_utf8() > limit {
                break;
            }
            target.push(ch);
        }
        Action::Consumed
    }

    pub(super) fn backspace(&mut self) -> Action {
        let Some(focus) = self.edit_focus else {
            return Action::Ignored;
        };
        self.edit_text[focus].pop();
        Action::Consumed
    }

    fn candidate_rect(row: usize) -> [f32; 4] {
        [182.0, 18.0 + row as f32 * 18.0, 170.0, 17.0]
    }

    fn l2_extra_slots(&self) -> usize {
        if self.variant == Variant::L2Recycle {
            1
        } else {
            2
        }
    }

    // AbstractScrollerMenu data: total_count 0-1, current_count 2-3, experience 4-5,
    // max_row 6, row 7; getMaxScroll is max(0, max_row - 6).
    fn l2_row(&self) -> i32 {
        self.data.get(7).copied().unwrap_or(0)
    }

    fn l2_max_scroll(&self) -> i32 {
        (self.data.get(6).copied().unwrap_or(0) - 6).max(0)
    }

    fn button_enabled(&self, act: &str) -> bool {
        match (self.variant, act) {
            // AbstractScrollerScreen.keyPressed: up while scroll > 0, down below getMaxScroll.
            (Variant::L2Filtered | Variant::L2Recycle, "up") => self.l2_row() > 0,
            (Variant::L2Filtered | Variant::L2Recycle, "down") => {
                self.l2_row() < self.l2_max_scroll()
            }
            // UpgradeMenu/AugmentMenu.clickMenuButton(0): 0 < exp_cost <= experience.
            (Variant::L2Upgrade | Variant::L2Augment, "apply") => {
                let cost = l2_int(&self.data, 2);
                cost > 0 && cost <= l2_int(&self.data, 0)
            }
            _ => true,
        }
    }

    // AbstractScrollerMenu.clickMenuButton on the client: 100 moves the row up, 101 down.
    fn l2_scroll(&mut self, act: &str) -> Action {
        if !self.button_enabled(act) {
            return Action::Consumed;
        }
        let up = act == "up";
        if self.data.len() < 8 {
            self.data.resize(8, 0);
        }
        self.data[7] += if up { -1 } else { 1 };
        Action::Button(if up { 100 } else { 101 })
    }

    // RecycleMenuScreen.click(id) toggles sel bit id - 2 before AbstractScrollerScreen.click.
    // sel is a BoolArrayDataSlot(36) starting at data slot 12.
    fn l2_toggle_recycle_selection(&mut self, cell: usize) {
        let word = 12 + cell / 16;
        if self.data.len() <= word {
            self.data.resize(word + 1, 0);
        }
        self.data[word] ^= 1 << (cell % 16);
    }

    // RavenEnchantmentScreen.updateDraggedValue: clamp(round(clamp((x - 59) / 110, 0, 1) * 100),
    // 0, max), where max is 100 for quanta and arcana and the MAX_ETERNA attribute for eterna.
    fn raven_slider_click(&mut self, point: (f32, f32)) -> Option<Action> {
        let stat = RAVEN_SLIDERS
            .iter()
            .position(|rect| contains(*rect, point))?;
        let fraction = ((point.0 - 59.0) / 110.0).clamp(0.0, 1.0);
        let value = ((fraction * 100.0).round() as i32).clamp(0, 100);
        if self.raven_stats[stat] == value {
            return Some(Action::Consumed);
        }
        self.raven_stats[stat] = value;
        Some(self.raven_stats_packet())
    }

    // SetRavenStatsPayload: ByteBufCodecs.INT for eterna, quanta and arcana.
    fn raven_stats_packet(&self) -> Action {
        let mut w = Writer::new();
        for value in self.raven_stats {
            w.i32(value);
        }
        Action::Send(RAVEN_STATS_CHANNEL, w.data)
    }

    pub(super) fn phantom_click(
        &mut self,
        point: (f32, f32),
        button: u8,
        cursor_wire_767: &[u8],
    ) -> Action {
        if self.variant != Variant::SolsAsterTable || !self.phantom_enabled {
            return Action::Ignored;
        }
        for i in 0..2 {
            if contains([70.0 + i as f32 * 20.0, 160.0, 18.0, 18.0], point) {
                if self.phantom_locked {
                    return Action::Consumed;
                }
                let mut w = Writer::new();
                w.varint(i);
                if button == 1 {
                    return Action::Send("solsrelicsystem:phantom_slot_toggle", w.data);
                }
                if button != 0 {
                    return Action::Consumed;
                }
                w.bytes(cursor_wire_767);
                return Action::Send("solsrelicsystem:phantom_slot_update", w.data);
            }
        }
        Action::Ignored
    }

    fn cannon_packet(&self, ignite: bool) -> Action {
        self.cannon_packet_flags(ignite, false)
    }

    fn cannon_packet_flags(&self, ignite: bool, release: bool) -> Action {
        let mut w = Writer::new();
        for value in self.cannon_rotation {
            w.f32(value);
        }
        w.u8(self.cannon_power);
        w.bool(ignite);
        w.bool(release);
        w.bool(false); // Ballistic data is server-authoritative.
        if let Some(pos) = self.pos_raw {
            w.bool(true);
            w.i64(pos);
        } else if let Some(entity) = self.target_entity {
            w.bool(false);
            w.varint(entity);
        } else {
            return Action::Ignored;
        }
        w.bool(self.cannon_user.is_some());
        if let Some(user) = self.cannon_user {
            w.uuid(user);
        }
        Action::Send(SUPP_SYNC_CANNON_CHANNEL, w.data)
    }

    fn pipez_submit(&self) -> Action {
        let Some(mut filter) = self.pipe_filter.clone() else {
            return Action::Consumed;
        };
        filter.item = self.edit_text[0].clone();
        if !self.edit_text[1].is_empty() {
            let text = self.edit_text[1].trim();
            let Ok((tag @ Tag::Compound(_), used)) = horizon_world::nbt::parse_snbt(text) else {
                return Action::Consumed;
            };
            if used != text.len() {
                return Action::Consumed;
            }
            filter.metadata = Some(tag);
        }
        if !self.edit_text[2].is_empty() {
            let coords = self.edit_text[2]
                .split(',')
                .map(|v| v.trim().parse::<i32>())
                .collect::<std::result::Result<Vec<_>, _>>();
            let Ok(coords) = coords else {
                return Action::Consumed;
            };
            if coords.len() != 4 || !(0..6).contains(&coords[3]) {
                return Action::Consumed;
            }
            filter.destination = Some((
                horizon_protocol::buf::pack_block_pos([coords[0], coords[1], coords[2]]),
                coords[3],
            ));
        }
        let Some(tag) = filter.to_tag() else {
            return Action::Consumed;
        };
        let mut w = Writer::new();
        w.nbt(&tag);
        w.i32(self.pipez_index);
        Action::Send("pipez:update_filter", w.data)
    }

    pub(super) fn open(id: &str, extra: &[u8]) -> Option<Result<Self>> {
        let variant = Variant::from_id(id)?;
        Some(Self::decode(variant, extra))
    }

    fn decode(variant: Variant, extra: &[u8]) -> Result<Self> {
        let mut r = Reader::new(extra);
        let mut pos_raw = None;
        let mut pos = None;
        let mut target_entity = None;
        let mut pipez_index = 0;
        let mut facing = 0;
        let mut chest_idx = 0;
        let mut raven_stats = [0; 3];
        let mut pipe_filter = None;

        match variant {
            Variant::ApothSalvage
            | Variant::ApothAugmenting
            | Variant::ApothGemCase
            | Variant::ApothEnchanting
            | Variant::ApothLibrary
            | Variant::IronsScrollForge => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing BlockPos menu data"));
                    }
                }
            }
            Variant::ApothRavenEnchanting => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    raven_stats = [r.i32()?, r.i32()?, r.i32()?];
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing raven enchanting menu data"));
                    }
                }
            }
            Variant::L2Filtered
            | Variant::L2Recycle
            | Variant::L2Upgrade
            | Variant::L2Dissolve
            | Variant::L2Augment
            | Variant::L2Shape => {
                if !extra.is_empty() {
                    chest_idx = r.i32()?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing l2artifacts menu data"));
                    }
                }
            }
            Variant::SuppPresent
            | Variant::SuppTrappedPresent
            | Variant::SuppNoticeBoard
            | Variant::SuppCannon => {
                if !extra.is_empty() {
                    if r.bool()? {
                        let raw = r.i64()?;
                        pos_raw = Some(raw);
                        pos = Some(unpack_block_pos(raw));
                    } else {
                        target_entity = Some(r.varint()?);
                    }
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing Moonlight target data"));
                    }
                }
            }
            Variant::PipezExtract => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    facing = r.varint()?;
                    pipez_index = r.i32()?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing pipez:extract data"));
                    }
                }
            }
            Variant::PipezFilter => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    facing = r.varint()?;
                    pipez_index = r.i32()?;
                    pipe_filter = Some(PipeFilter::read(&mut r)?);
                    if !(0..6).contains(&facing) || r.remaining() != 0 {
                        return Err(Error::new("invalid Pipez filter menu data"));
                    }
                }
            }
            Variant::IfConveyor | Variant::IfTransporter => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    facing = r.varint()?;
                    if !(0..6).contains(&facing) || r.remaining() != 0 {
                        return Err(Error::new("invalid IndustrialForegoing menu data"));
                    }
                }
            }
            Variant::ApothGemCutting
            | Variant::IronsInscription
            | Variant::IronsTransmog
            | Variant::SolsAsterTable
            | Variant::MahouMysticCode
            | Variant::SuppRedMerchant
            | Variant::ChippedWorkbench
            | Variant::TfUncrafting => {}
        }

        Ok(Self {
            variant,
            own_slots: variant.base_own_slots(),
            pos_raw,
            pos,
            target_entity,
            pipez_index,
            facing,
            chest_idx,
            data: vec![0; 16],
            raven_stats,
            preview_label: None,
            trades: Vec::new(),
            trade_offset: 0,
            selected_trade: None,
            candidates: if variant == Variant::IronsTransmog {
                vec![(0, "Remove transmog".into(), None)]
            } else {
                Vec::new()
            },
            candidate_offset: 0,
            selected_candidate: None,
            details: Vec::new(),
            detail_offset: 0,
            enchanting_stats: None,
            clues: Default::default(),
            clues_complete: [false; 3],
            enchantment_info: Vec::new(),
            reroll_affix: None,
            edit_text: [
                if variant == Variant::IronsTransmog {
                    "ffffff".into()
                } else {
                    pipe_filter
                        .as_ref()
                        .map(|f| f.item.clone())
                        .unwrap_or_default()
                },
                String::new(),
                String::new(),
            ],
            pipe_filter,
            edit_focus: None,
            uncraft_config: UncraftConfig::default(),
            sols_preview: None,
            sols_pity: [-1; 2],
            phantom: [None, None],
            phantom_active: [false; 2],
            phantom_locked: false,
            phantom_lock_seconds: 0,
            phantom_enabled: true,
            sols_config: None,
            cannon_rotation: [0.0, 0.0, 0.0, 1.0],
            cannon_power: 1,
            cannon_user: None,
            machine_sync: None,
            chipped_input: None,
            candidate_source: String::new(),
            machine_kind: String::new(),
            machine_filter_slot: None,
            pipe_filters: Vec::new(),
            selected_filter: None,
            pipe_modes: [0; 3],
            pipe_types: &[],
            notice_pages: Vec::new(),
            notice_page: 0,
            notice_line: 0,
            cannon_released: false,
            forge_closed: false,
            gem_ids: Vec::new(),
            affixes_validated: false,
            raw_affixes:Vec::new(),
            registry_revision:u64::MAX,
            affix_registry:Arc::default(),rarity_registry:Arc::default(),
            augment_category:None,augment_rarity:None,
            l2_filters:None,l2_group:0,l2_offset:0,
        })
    }

    pub(super) fn slot_count(&self) -> usize {
        self.own_slots
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        if self.variant != Variant::IfTransporter {
            return None;
        }
        self.own_slots = count.checked_sub(36)?;
        Some(self.own_slots)
    }

    pub(super) fn wire_slot_count(&self) -> usize {
        self.own_slots
            + 36
            + if self.variant.has_armor() { 4 } else { 0 }
            + usize::from(self.variant.has_offhand())
    }

    pub(super) fn filter_slots(&self, slots: &mut Vec<usize>) {
        if self.variant.has_armor() {
            for armor in 500..=503 {
                if !slots.contains(&armor) {
                    slots.push(armor);
                }
            }
        }
        if self.variant.has_offhand() && !slots.contains(&504) {
            slots.push(504);
        }
    }

    pub(super) fn incoming_slot(&self, wire: usize) -> Option<usize> {
        match self.variant {
            Variant::IronsTransmog => match wire {
                0..27 => Some(9 + wire),
                27..36 => Some(wire - 27),
                36..40 => Some(503 - (wire - 36)),
                40 => Some(300),
                _ => None,
            },
            Variant::SolsAsterTable => match wire {
                0..2 => Some(own_slot_id(wire)),
                2..6 => Some(503 - (wire - 2)),
                6 => Some(504),
                7..34 => Some(9 + (wire - 7)),
                34..43 => Some(wire - 34),
                _ => None,
            },
            _ if self.variant.player_before_own() => {
                if wire < 36 {
                    if self.variant.hotbar_first() {
                        Some(wire)
                    } else if wire < 27 {
                        Some(9 + wire)
                    } else {
                        Some(wire - 27)
                    }
                } else {
                    let o = wire - 36;
                    (o < self.own_slots).then_some(own_slot_id(o))
                }
            }
            _ => {
                if wire < self.own_slots {
                    Some(own_slot_id(wire))
                } else {
                    let p = wire - self.own_slots;
                    match p {
                        0..27 => Some(9 + p),
                        27..36 => Some(p - 27),
                        _ => None,
                    }
                }
            }
        }
    }

    pub(super) fn set_data(&mut self, index: i32, value: i32) {
        if let Ok(idx) = usize::try_from(index)
            && idx < 64
        {
            if idx >= self.data.len() {
                self.data.resize(idx + 1, 0);
            }
            self.data[idx] = value;
        }
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        if (500..=503).contains(&slot) && self.variant.has_armor() {
            let idx = 503 - slot;
            return Some(if self.variant == Variant::SolsAsterTable {
                (46.0, 184.0 + idx as f32 * 18.0)
            } else {
                (6.0, 26.0 + idx as f32 * 18.0)
            });
        }
        if slot == 504 && self.variant.has_offhand() {
            return Some((106.0, 238.0));
        }
        if (0..36).contains(&slot) {
            let (_, h) = self.variant.size();
            let (px, my, hy) = match self.variant {
                Variant::ApothAugmenting => (8.0, 140.0, 198.0),
                Variant::SuppNoticeBoard | Variant::IronsInscription => (8.0, 84.0, 142.0),
                Variant::IronsScrollForge => (29.0, 84.0, 142.0),
                // TransmogTableMenu: addPlayerInventory(19, 118), addPlayerHotbar(19, 176).
                Variant::IronsTransmog => (19.0, 118.0, 176.0),
                // ContainerTransporter.createPlayerInventory: hotbar y 142, rows from y 84.
                Variant::IfTransporter => (8.0, 84.0, 142.0),
                Variant::SuppRedMerchant => (108.0, 84.0, 142.0),
                Variant::SolsAsterTable => (154.0, 184.0, 242.0),
                Variant::ChippedWorkbench => (86.0, 167.0, 225.0),
                _ => (8.0, h - 82.0, h - 24.0),
            };
            return match slot {
                0..=8 => Some((px + slot as f32 * 18.0, hy)),
                9..=35 => {
                    let i = slot - 9;
                    Some((px + (i % 9) as f32 * 18.0, my + (i / 9) as f32 * 18.0))
                }
                _ => None,
            };
        }
        let own = own_slot_index(slot)?;
        if own >= self.own_slots {
            return None;
        }
        match self.variant {
            Variant::MahouMysticCode => [(44.0, 20.0), (80.0, 20.0), (116.0, 20.0)]
                .get(own)
                .copied(),
            Variant::ApothAugmenting => [(16.0, 16.0), (16.0, 41.0)].get(own).copied(),
            Variant::ApothGemCutting => {
                [(62.0, 45.0), (62.0, 12.0), (33.0, 64.0), (90.0, 64.0)]
                    .get(own)
                    .copied()
            }
            Variant::ApothSalvage => {
                let (left, columns, index) = if own < 12 {
                    (17.0, 4, own)
                } else {
                    (124.0, 2, own - 12)
                };
                Some((
                    left + (index % columns) as f32 * 19.0,
                    17.0 + (index / columns) as f32 * 19.0,
                ))
            }
            Variant::ApothLibrary => [(142.0, 77.0), (142.0, 106.0), (142.0, 18.0)]
                .get(own)
                .copied(),
            Variant::ApothGemCase => match own {
                0 => Some((142.0, 99.0)),
                1 => Some((142.0, 18.0)),
                2..=7 => Some((21.0 + (own - 2) as f32 * 18.0, 91.0)),
                _ => Some((
                    -45.0 + ((own - 8) % 2) as f32 * 18.0,
                    37.0 + ((own - 8) / 2) as f32 * 18.0,
                )),
            },
            // ShapeMenu with the l2artifacts "shape" menu_layout: OUTPUT, ARTIFACT_MAIN,
            // BOOST_MAIN, then the ARTIFACT_SUB, STAT_SUB and BOOST_SUB rows.
            Variant::L2Shape => match own {
                0 => Some((98.0, 89.0)),
                1 => Some((98.0, 35.0)),
                2 => Some((134.0, 35.0)),
                3..=6 => Some((8.0 + (own - 3) as f32 * 18.0, 35.0)),
                7..=10 => Some((8.0 + (own - 7) as f32 * 18.0, 17.0)),
                _ => Some((8.0 + (own - 11) as f32 * 18.0, 53.0)),
            },
            // UpgradeMenu and AugmentMenu: "input" at (80, 21), then in_0..in_2.
            Variant::L2Upgrade | Variant::L2Augment => {
                [(80.0, 21.0), (8.0, 21.0), (26.0, 21.0), (44.0, 21.0)]
                    .get(own)
                    .copied()
            }
            // ApothEnchantmentMenu: item (15, 47), lapis (35, 47).
            Variant::ApothRavenEnchanting => [(15.0, 47.0), (35.0, 47.0)].get(own).copied(),
            // TransporterTile augments: SidedInventoryComponent at (180, 11), range 1x4.
            Variant::IfTransporter => Some((180.0, 11.0 + own as f32 * 18.0)),
            Variant::IronsInscription => [(17.0, 21.0), (17.0, 53.0), (208.0, 136.0)]
                .get(own)
                .copied(),
            Variant::IronsScrollForge => [(12.0, 17.0), (35.0, 17.0), (58.0, 17.0), (35.0, 47.0)]
                .get(own)
                .copied(),
            Variant::IronsTransmog => Some((33.0, 54.0)),
            Variant::SuppPresent => Some((17.0, 20.0)),
            Variant::SuppTrappedPresent => Some((62.0, 36.0)),
            Variant::SuppNoticeBoard => Some((35.0, 33.0)),
            Variant::SuppCannon => [Some((38.0, 35.0)), Some((85.0, 35.0))][own],
            Variant::SuppRedMerchant => [
                Some((136.0, 37.0)),
                Some((162.0, 37.0)),
                Some((220.0, 37.0)),
            ][own],
            Variant::PipezExtract => Some((9.0, 81.0)),
            Variant::SolsAsterTable => [(243.0, 67.0), (307.0, 67.0)].get(own).copied(),
            Variant::TfUncrafting => match own {
                0 => Some((13.0, 35.0)),
                1 => Some((147.0, 35.0)),
                2..=10 => Some((-10000.0, -10000.0)),
                11..=19 => {
                    let i = own - 11;
                    Some((62.0 + (i % 3) as f32 * 18.0, 17.0 + (i / 3) as f32 * 18.0))
                }
                _ => None,
            },
            Variant::L2Dissolve => {
                if own < 2 {
                    Some((148.0, if own == 0 { 40.0 } else { 94.0 }))
                } else {
                    let cell = own - 2;
                    Some((
                        27.0 + (cell % 6) as f32 * 18.0,
                        18.0 + (cell / 6) as f32 * 18.0,
                    ))
                }
            }
            // FilteredMenu ("filtered" layout): input (143, 35), output (143, 89), grid at
            // (26, 17). RecycleMenu ("recycle" layout) has only the input before the grid.
            Variant::L2Filtered | Variant::L2Recycle => {
                let extra = self.l2_extra_slots();
                if own < extra {
                    Some((143.0, if own == 0 { 35.0 } else { 89.0 }))
                } else {
                    Some(l2_grid_cell(own - extra))
                }
            }
            _ => Some((
                8.0 + (own % 9) as f32 * 18.0,
                18.0 + (own / 9) as f32 * 18.0,
            )),
        }
    }

    pub(super) fn payload(
        &mut self,
        channel: &str,
        bytes: &[u8],
        active_window: i32,
    ) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            "apotheosis:gem_case_select" if self.variant == Variant::ApothGemCase => {
                let id = r.string(32767)?;
                finish(&r)?;
                if !valid_resource(&id) {
                    return Err(Error::new("invalid selected gem"));
                }
                self.selected_candidate = self
                    .gem_ids
                    .iter()
                    .position(|name| *name == id)
                    .map(|i| i as i32);
                self.details = vec![format!("Selected gem: {id}")];
                Ok(true)
            }
            APOTHEOSIS_REROLL_CHANNEL if self.variant == Variant::ApothAugmenting => {
                let affix = r.string(32767)?;
                finish(&r)?;
                self.details = vec![format!("New affix: {affix}")];
                self.reroll_affix = Some(affix);
                Ok(true)
            }
            APOTHIC_STATS_CHANNEL if self.enchanting() => {
                let stats = [
                    finite_f32(&mut r)?,
                    finite_f32(&mut r)?,
                    finite_f32(&mut r)?,
                ];
                let clues = r.i32()?;
                let n = r.count(4096)?;
                let blacklist = (0..n)
                    .map(|_| registered_holder(&mut r))
                    .collect::<Result<Vec<_>>>()?;
                let treasure = r.bool()?;
                let stable = r.bool()?;
                finish(&r)?;
                self.enchanting_stats = Some(
                    json!({"eterna":stats[0],"quanta":stats[1],"arcana":stats[2],"clues":clues,"blacklist":blacklist,"treasure":treasure,"stable":stable}),
                );
                self.details = vec![
                    format!("Eterna {:.1}  Quanta {:.1}", stats[0], stats[1]),
                    format!("Arcana {:.1}  Clues {clues}", stats[2]),
                    format!("Treasure {treasure}  Stable {stable}"),
                ];
                Ok(true)
            }
            APOTHIC_INFO_CHANNEL if self.enchanting() => {
                let count = r.count(4096)?;
                let mut info = Vec::with_capacity(count);
                for _ in 0..count {
                    let key = registered_holder(&mut r)?;
                    let enchantment = registered_holder(&mut r)?;
                    let max_level = r.varint()?;
                    let max_table_level = r.varint()?;
                    let weight = r.varint()?;
                    let min_power = read_power(&mut r)?;
                    let max_power = read_power(&mut r)?;
                    info.push(json!({"id":key,"enchantment":enchantment,"max_level":max_level,"max_table_level":max_table_level,"weight":weight,"min_power":min_power,"max_power":max_power}));
                }
                finish(&r)?;
                self.enchantment_info = info;
                Ok(true)
            }
            SUPP_SYNC_CANNON_CHANNEL if self.variant == Variant::SuppCannon => {
                let rotation = [
                    finite_f32(&mut r)?,
                    finite_f32(&mut r)?,
                    finite_f32(&mut r)?,
                    finite_f32(&mut r)?,
                ];
                let power = r.u8()?;
                let _ignite = r.bool()?;
                let _stop = r.bool()?;
                if r.bool()? {
                    for _ in 0..3 {
                        finite_f32(&mut r)?;
                    }
                }
                let (pos, entity) = read_target(&mut r)?;
                let user = if r.bool()? { Some(r.uuid()?) } else { None };
                finish(&r)?;
                if pos != self.pos_raw || entity != self.target_entity {
                    return Ok(false);
                }
                self.cannon_rotation = rotation;
                self.cannon_power = power;
                self.cannon_user = user;
                self.details = vec![format!("Power {power}")];
                Ok(true)
            }
            // TransporterSyncMessage fields: pos, sync, then direction and originDirection as
            // Titanium VarInt ints.
            IF_TRANSPORTER_SYNC_CHANNEL if self.variant == Variant::IfTransporter => {
                let pos = r.i64()?;
                let sync = r.nbt()?;
                let direction = r.varint()?;
                let _origin = r.varint()?;
                finish(&r)?;
                if self.pos_raw != Some(pos) || self.facing != direction {
                    return Ok(false);
                }
                self.details = vec![format!("Transporter {}", tag_to_json(&sync))];
                self.machine_sync = Some(sync);
                Ok(true)
            }
            SUPP_SYNC_TRADES_CHANNEL if self.variant == Variant::SuppRedMerchant => {
                if r.varint()? != active_window {
                    return Ok(false);
                }
                let count = r.count(r.remaining())?;
                let translated = p767::body767_to_777(MERCHANT_OFFERS, bytes)
                    .ok_or_else(|| Error::new("failed to translate red merchant offers"))?;
                let Clientbound::MerchantOffers(packet) =
                    Clientbound::decode(MERCHANT_OFFERS, &translated)?
                else {
                    return Err(Error::new("expected red merchant offers"));
                };
                if packet.offers.len() != count {
                    return Err(Error::new("incomplete red merchant offers"));
                }
                self.trades = packet.offers.into_iter().map(Trade::from).collect();
                self.trade_offset = self
                    .trade_offset
                    .min(self.trades.len().saturating_sub(VISIBLE_TRADES));
                self.selected_trade = self.selected_trade.filter(|&i| i < self.trades.len());
                Ok(true)
            }
            APOTHIC_CLUE_CHANNEL if self.enchanting() => {
                let slot = usize::try_from(r.i32()?)
                    .map_err(|_| Error::new("invalid enchanting clue slot"))?;
                if slot >= 3 {
                    return Err(Error::new("invalid enchanting clue slot"));
                }
                let count = r.count(4096)?;
                let clues = (0..count)
                    .map(|_| Ok((registered_holder(&mut r)?, r.varint()?)))
                    .collect::<Result<Vec<_>>>()?;
                let all = r.bool()?;
                finish(&r)?;
                self.clues[slot] = clues;
                self.clues_complete[slot] = all;
                Ok(true)
            }
            SOLS_MILESTONE_CHANNEL
            | SOLS_CORE_PREVIEW_CHANNEL
            | SOLS_REROLL_PREVIEW_CHANNEL
            | SOLS_REROLL_RESULT_CHANNEL
            | SOLS_RECYCLE_PREVIEW_CHANNEL
            | SOLS_ASCENSION_PREVIEW_CHANNEL
            | SOLS_ASCENSION_RESULT_CHANNEL
                if self.variant == Variant::SolsAsterTable =>
            {
                let (name, preview) = read_sols_preview(channel, &mut r)?;
                finish(&r)?;
                self.preview_label = Some(if preview.success {
                    name
                } else {
                    format!("Could not update {name}")
                });
                self.details = preview.lines.clone();
                self.detail_offset = 0;
                self.sols_pity = [-1; 2];
                self.sols_preview = Some(preview);
                Ok(true)
            }
            SOLS_PHANTOM_SYNC_CHANNEL if self.variant == Variant::SolsAsterTable => {
                let phantom = [decode_slot_767(&mut r)?, decode_slot_767(&mut r)?];
                let active = [r.bool()?, r.bool()?];
                let locked = r.bool()?;
                let seconds = r.varint()?;
                finish(&r)?;
                self.phantom = phantom;
                self.phantom_active = active;
                self.phantom_locked = locked;
                self.phantom_lock_seconds = seconds.max(0);
                Ok(true)
            }
            SOLS_CONFIG_SYNC_CHANNEL if self.variant == Variant::SolsAsterTable => {
                let enabled = r.bool()?;
                let base_crit = [finite_f64(&mut r)?, finite_f64(&mut r)?];
                let flags = [r.bool()?, r.bool()?, r.bool()?, r.bool()?, r.bool()?];
                let base_xp = r.i32()?;
                let xp_scale = finite_f64(&mut r)?;
                let interval = r.i32()?;
                let max_substats = r.i32()?;
                let mut scales = Vec::new();
                for _ in 0..7 {
                    scales.push(finite_f64(&mut r)?);
                }
                finish(&r)?;
                self.phantom_enabled = enabled && flags[4];
                self.sols_config = Some(
                    json!({"enabled":enabled,"base_crit":base_crit,"flags":flags,"base_xp":base_xp,"xp_scale":xp_scale,"interval":interval,"max_substats":max_substats,"scales":scales}),
                );
                Ok(true)
            }
            SUPP_CONTROL_CANNON_CHANNEL if self.variant == Variant::SuppCannon => {
                let (pos, entity) = read_target(&mut r)?;
                finish(&r)?;
                self.pos_raw = pos;
                self.pos = pos.map(unpack_block_pos);
                self.target_entity = entity;
                self.cannon_released = false;
                Ok(true)
            }
            IF_CONVEYOR_SYNC_CHANNEL if self.variant == Variant::IfConveyor => {
                let pos = r.i64()?;
                let entity = r.i32()?;
                let _facing = r.string(32767)?;
                finish(&r)?;
                if Some(pos) != self.pos_raw {
                    return Ok(false);
                }
                self.target_entity = Some(entity);
                Ok(true)
            }
            TF_SYNC_UNCRAFTING_CHANNEL if self.variant == Variant::TfUncrafting => {
                let costs = [finite_f64(&mut r)?, finite_f64(&mut r)?];
                let flags = [r.bool()?, r.bool()?, r.bool()?, r.bool()?];
                let n1 = r.count(65536)?;
                let recipes = (0..n1)
                    .map(|_| r.string(32767))
                    .collect::<Result<Vec<_>>>()?;
                let recipe_whitelist = r.bool()?;
                let n2 = r.count(65536)?;
                let namespaces = (0..n2)
                    .map(|_| r.string(32767))
                    .collect::<Result<Vec<_>>>()?;
                let namespace_whitelist = r.bool()?;
                finish(&r)?;
                self.uncraft_config = UncraftConfig {
                    costs,
                    flags,
                    recipes,
                    recipe_whitelist,
                    namespaces,
                    namespace_whitelist,
                };
                self.details = vec![
                    format!("Uncraft x{}  Repair x{}", costs[0], costs[1]),
                    format!(
                        "Switching {}  Uncrafting {}",
                        !flags[1],
                        !(flags[2] || flags[3])
                    ),
                ];
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::ApothSalvage => &[("salvage", "Salvage")],
            Variant::ApothGemCutting => &[("cut", "Cut")],
            Variant::ApothAugmenting => &[
                ("upgrade", "Upgrade"),
                ("reroll", "Reroll"),
                ("cprev", "Previous"),
                ("cnext", "Next"),
            ],
            Variant::ApothGemCase => &[
                ("gem1", "Upgrade chipped"),
                ("gem2", "Upgrade flawed"),
                ("gem3", "Upgrade normal"),
                ("gem4", "Upgrade flawless"),
                ("gem5", "Upgrade perfect"),
                ("cprev", "Previous"),
                ("cnext", "Next"),
            ],
            Variant::ApothEnchanting => &[("e0", "Ench #1"), ("e1", "Ench #2"), ("e2", "Ench #3")],
            Variant::ApothRavenEnchanting => &[
                ("e0", "Enchant 1"),
                ("e1", "Enchant 2"),
                ("e2", "Enchant 3"),
                ("eterna+", "Eterna +"),
                ("eterna-", "Eterna -"),
                ("quanta+", "Quanta +"),
                ("quanta-", "Quanta -"),
                ("arcana+", "Arcana +"),
                ("arcana-", "Arcana -"),
            ],
            Variant::ApothLibrary => &[
                ("extract", "Extract +1"),
                ("extract_max", "Extract max"),
                ("cprev", "Previous"),
                ("cnext", "Next"),
            ],
            Variant::IronsInscription => &[
                ("inscribe", "Inscribe"),
                ("cprev", "Previous"),
                ("cnext", "Next"),
            ],
            Variant::IronsScrollForge => &[("cprev", "Previous"), ("cnext", "Next")],
            Variant::IronsTransmog => &[
                ("transmog", "Apply color"),
                ("color", "Color hex"),
                ("cprev", "Previous"),
                ("cnext", "Next"),
            ],
            Variant::L2Filtered => &[("up", "Up"), ("down", "Down")],
            Variant::L2Recycle => &[
                ("recycle", "Recycle"),
                ("all", "All"),
                ("none", "None"),
                ("up", "Up"),
                ("down", "Down"),
            ],
            Variant::L2Upgrade | Variant::L2Augment => &[("apply", "Apply")],
            Variant::L2Dissolve => &[("up", "Up"), ("down", "Down")],
            Variant::MahouMysticCode => &[
                ("switch0", "Select slot 1"),
                ("switch1", "Select slot 2"),
                ("switch2", "Select slot 3"),
            ],
            Variant::SuppNoticeBoard => &[
                ("page_prev", "Previous page"),
                ("page_next", "Next page"),
                ("line_prev", "Scroll up"),
                ("line_next", "Scroll down"),
            ],
            Variant::SuppTrappedPresent => &[("pack", "Pack")],
            Variant::PipezExtract => &[
                ("dist", "Distribution"),
                ("mode", "Filter mode"),
                ("red", "Redstone"),
                ("filter_new", "Add filter"),
                ("filter_edit", "Edit filter"),
                ("filter_remove", "Remove filter"),
                ("cprev", "Previous"),
                ("cnext", "Next"),
            ],
            Variant::PipezFilter => &[
                ("submit", "Save"),
                ("back", "Cancel"),
                ("exact", "Exact NBT"),
                ("invert", "Invert"),
                ("clear_nbt", "Clear NBT"),
                ("clear_dest", "Clear target"),
            ],
            Variant::IfConveyor => match self.machine_kind.as_str() {
                "splitting" => &[("ratio+", "Ratio +"), ("ratio-", "Ratio -")],
                "extraction" | "dropping" => {
                    &[("whitelist", "Whitelist"), ("filter_set", "Set filter")]
                }
                "insertion" => &[
                    ("whitelist", "Whitelist"),
                    ("option", "Full area"),
                    ("filter_set", "Set filter"),
                ],
                "detector" => &[
                    ("whitelist", "Whitelist"),
                    ("option", "Invert"),
                    ("filter_set", "Set filter"),
                ],
                "bouncing" | "blinking" => &[
                    ("whitelist", "Whitelist"),
                    ("horizontal+", "Horizontal +"),
                    ("horizontal-", "Horizontal -"),
                    ("vertical+", "Vertical +"),
                    ("vertical-", "Vertical -"),
                    ("filter_set", "Set filter"),
                ],
                _ => &[],
            },
            Variant::IfTransporter
                if matches!(self.machine_kind.as_str(), "item" | "fluid" | "world") =>
            {
                &[
                    ("whitelist", "Whitelist"),
                    ("option", "Regulate"),
                    ("filter_set", "Set filter"),
                    ("amount+", "Amount +"),
                    ("amount-", "Amount -"),
                ]
            }
            Variant::SuppCannon => &[
                ("power+", "Power +"),
                ("power-", "Power -"),
                ("yaw+", "Yaw +"),
                ("yaw-", "Yaw -"),
                ("pitch+", "Pitch +"),
                ("pitch-", "Pitch -"),
                ("capply", "Apply"),
                ("fire", "Fire"),
            ],
            Variant::ChippedWorkbench => &[
                ("craft", "Replace"),
                ("craft_all", "Replace all"),
                ("cprev", "Previous"),
                ("cnext", "Next"),
            ],
            Variant::SolsAsterTable => &[
                ("confirm", "Confirm"),
                ("cancel", "Cancel"),
                ("keep", "Keep new"),
                ("revert", "Keep old"),
                ("again", "Upgrade again"),
                ("pity0", "Pity stat 1"),
                ("pity1", "Pity stat 2"),
                ("dprev", "Details up"),
                ("dnext", "Details down"),
            ],
            // UncraftingScreen.init skips the ingredient pair when disableIngredientSwitching.
            Variant::TfUncrafting if self.uncraft_config.flags[1] => &[
                ("uncraft_next", "> Next uncraft"),
                ("uncraft_prev", "< Previous uncraft"),
                ("recipe_next", "> Next recipe"),
                ("recipe_prev", "< Previous recipe"),
            ],
            Variant::TfUncrafting => &[
                ("uncraft_next", "> Next uncraft"),
                ("uncraft_prev", "< Previous uncraft"),
                ("ingredient_next", "> Next ingredient"),
                ("ingredient_prev", "< Previous ingredient"),
                ("recipe_next", "> Next recipe"),
                ("recipe_prev", "< Previous recipe"),
            ],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        if self.variant == Variant::SuppTrappedPresent {
            // TrappedPresentScreen.init: PackButton at (leftPos + 60 + 33, topPos + 33), 22x22.
            return [93.0, 33.0, 22.0, 22.0];
        }
        if self.variant == Variant::ApothGemCase {
            return [182.0, 132.0 + idx as f32 * 12.0, 170.0, 11.0];
        }
        if self.variant == Variant::MahouMysticCode {
            return [8.0 + idx as f32 * 54.0, 38.0, 52.0, 12.0];
        }
        match self.variant {
            // SalvagingScreen.init: SimpleTexButton at (left + 98, top + 34), 18x18.
            Variant::ApothSalvage => return [98.0, 34.0, 18.0, 18.0],
            // GemCuttingScreen.init: SimpleTexButton at (left + 135, top + 44), 18x18.
            Variant::ApothGemCutting => return [135.0, 44.0, 18.0, 18.0],
            // UpgradeMenuScreen/AugmentMenuScreen: mouseReleased over the "upgrade" comp.
            Variant::L2Upgrade | Variant::L2Augment => return [115.0, 20.0, 18.0, 18.0],
            // RecycleMenuScreen: mouseReleased over the "output" comp sends click(50).
            Variant::L2Recycle if idx == 0 => return [142.0, 88.0, 18.0, 18.0],
            // UncraftingScreen.init: CycleButton 14x9, CycleButtonMini 8x6.
            Variant::TfUncrafting => {
                return match self.buttons().get(idx).map(|(act, _)| *act) {
                    Some("uncraft_next") => [40.0, 22.0, 14.0, 9.0],
                    Some("uncraft_prev") => [40.0, 55.0, 14.0, 9.0],
                    Some("ingredient_next") => [27.0, 56.0, 8.0, 6.0],
                    Some("ingredient_prev") => [27.0, 63.0, 8.0, 6.0],
                    Some("recipe_next") => [121.0, 22.0, 14.0, 9.0],
                    Some("recipe_prev") => [121.0, 55.0, 14.0, 9.0],
                    _ => [0.0, 0.0, 0.0, 0.0],
                };
            }
            // WorkbenchScreen.init: the craft ImageButton at (left + 9, top + 101), 72x18.
            // "Replace all" stands in for craft() with shift held.
            Variant::ChippedWorkbench if idx < 2 => {
                return [
                    9.0,
                    101.0 + idx as f32 * 40.0,
                    72.0,
                    if idx == 0 { 18.0 } else { 15.0 },
                ];
            }
            Variant::SuppNoticeBoard => {
                return [
                    182.0 + (idx % 2) as f32 * 86.0,
                    30.0 + (idx / 2) as f32 * 15.0,
                    84.0,
                    13.0,
                ];
            }
            Variant::IronsInscription => return [65.0, 25.0 + idx as f32 * 18.0, 78.0, 15.0],
            Variant::IronsScrollForge => return [85.0, 45.0 + idx as f32 * 18.0, 78.0, 15.0],
            _ => {}
        }
        if matches!(self.variant, Variant::ApothAugmenting | Variant::ApothLibrary) {
            return [8.0, 62.0 + idx as f32 * 12.0, 124.0, 11.0];
        }
        if self.variant == Variant::IronsTransmog {
            // Paging moves to the side panel: TransmogTableMenu's player rows start at y 118.
            if idx >= 2 {
                return [182.0 + (idx - 2) as f32 * 86.0, 130.0, 84.0, 15.0];
            }
            return [50.0, 72.0 + idx as f32 * 18.0, 112.0, 15.0];
        }
        if self.variant == Variant::SolsAsterTable {
            return [
                226.0 + (idx % 2) as f32 * 64.0,
                99.0 + (idx / 2) as f32 * 15.0,
                62.0,
                14.0,
            ];
        }
        if self.variant == Variant::ChippedWorkbench {
            // Paging sits under the six candidate rows (y 18..125), which would shadow it.
            return [182.0 + (idx - 2) as f32 * 86.0, 130.0, 84.0, 15.0];
        }
        if self.variant == Variant::PipezExtract {
            return [70.0, 18.0 + idx as f32 * 17.0, 104.0, 15.0];
        }
        if self.variant == Variant::ApothRavenEnchanting && idx >= 3 {
            // The stat bars and player rows fill the left panel; the steppers go below the
            // details and clue text, one column per stat.
            return [
                182.0 + ((idx - 3) / 2) as f32 * 58.0,
                158.0 + ((idx - 3) % 2) as f32 * 18.0,
                56.0,
                15.0,
            ];
        }
        if matches!(
            self.variant,
            Variant::L2Filtered | Variant::L2Recycle | Variant::L2Dissolve
        ) {
            return [180.0, 18.0 + idx as f32 * 18.0, 28.0, 15.0];
        }
        if self.variant == Variant::SuppCannon {
            return [
                184.0 + (idx % 2) as f32 * 74.0,
                18.0 + (idx / 2) as f32 * 18.0,
                72.0,
                15.0,
            ];
        }
        if self.variant == Variant::IfTransporter {
            // Clear of the augment column at x 180..196.
            return [202.0, 18.0 + idx as f32 * 18.0, 150.0, 15.0];
        }
        if self.variant == Variant::IfConveyor {
            return [182.0, 18.0 + idx as f32 * 18.0, 170.0, 15.0];
        }
        [w - 76.0, 18.0 + idx as f32 * 18.0, 68.0, 15.0]
    }

    fn trade_rect(row: usize) -> [f32; 4] {
        [8.0, 16.0 + row as f32 * 18.0, 84.0, 17.0]
    }

    fn visible_trades(&self) -> impl Iterator<Item = (usize, &Trade)> {
        self.trades
            .iter()
            .enumerate()
            .skip(self.trade_offset)
            .take(VISIBLE_TRADES)
    }

    pub(super) fn visible_trade_items(&self) -> impl Iterator<Item = (&Stack, f32, f32)> {
        let trades = self
            .visible_trades()
            .enumerate()
            .flat_map(|(row, (_, trade))| {
                let [x, y, _, _] = Self::trade_rect(row);
                trade
                    .items
                    .iter()
                    .zip([x + 2.0, x + 20.0, x + 60.0])
                    .filter_map(move |(item, x)| Some((item.as_ref()?, x, y)))
            });
        let candidates = self
            .candidates
            .iter()
            .skip(self.candidate_offset)
            .take(6)
            .enumerate()
            .filter_map(|(row, (_, _, item))| {
                let [x, y, _, _] = Self::candidate_rect(row);
                Some((item.as_ref()?, x + 1.0, y))
            });
        let phantom = self
            .phantom
            .iter()
            .enumerate()
            .filter_map(|(i, item)| Some((item.as_ref()?, 70.0 + i as f32 * 20.0, 160.0)));
        trades.chain(candidates).chain(phantom)
    }

    fn click_trade(&mut self, point: (f32, f32)) -> Action {
        if contains(TRADE_PREV, point) {
            self.trade_offset = self.trade_offset.saturating_sub(1);
            return Action::Consumed;
        }
        if contains(TRADE_NEXT, point) {
            self.trade_offset =
                (self.trade_offset + 1).min(self.trades.len().saturating_sub(VISIBLE_TRADES));
            return Action::Consumed;
        }
        let Some((index, trade)) = self
            .visible_trades()
            .enumerate()
            .find_map(|(row, entry)| contains(Self::trade_rect(row), point).then_some(entry))
        else {
            return Action::Ignored;
        };
        if trade.out_of_stock {
            return Action::Consumed;
        }
        self.selected_trade = Some(index);
        let mut w = Writer::new();
        w.varint(index as i32);
        Action::Send(SUPP_SELECT_TRADE_CHANNEL, w.data)
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8, container_id: i32) -> Action {
        if self.variant == Variant::ApothGemCase && button == 1 {
            if self.selected_candidate.is_some() {
                for purity in 1..=5 {
                    if contains(self.button_rect(purity - 1), point) {
                        return gem_case_upgrade(purity as i32, true);
                    }
                }
            }
            return Action::Ignored;
        }
        if self.variant == Variant::ChippedWorkbench && button <= 1 {
            if let Some(slot) = (0..36).find(|slot| {
                self.slot_position(*slot)
                    .is_some_and(|(x, y)| contains([x, y, 16.0, 16.0], point))
            }) {
                if self.chipped_input != Some(slot) {
                    self.chipped_input = Some(slot);
                    self.candidate_source.clear();
                    self.set_candidates(Vec::new());
                }
            }
        }
        if button != 0 {
            return Action::Ignored;
        }
        if self.variant == Variant::ApothRavenEnchanting
            && let Some(action) = self.raven_slider_click(point)
        {
            return action;
        }
        if self.variant == Variant::SuppRedMerchant {
            return self.click_trade(point);
        }
        if self.variant == Variant::PipezExtract {
            for index in 0..self.pipe_types.len() {
                if contains([182.0 + index as f32 * 42.0, 132.0, 40.0, 15.0], point) {
                    let mut w = Writer::new();
                    w.i32(index as i32);
                    return Action::Send(PIPEZ_OPEN_EXTRACT_CHANNEL, w.data);
                }
            }
            if let Some(index) = (self.candidate_offset
                ..(self.candidate_offset + 6).min(self.pipe_filters.len()))
                .find(|index| contains(Self::candidate_rect(index - self.candidate_offset), point))
            {
                self.selected_filter = Some(index);
                return Action::Consumed;
            }
        }
        if self.variant == Variant::PipezFilter {
            self.edit_focus =
                (0..3).find(|i| contains([8.0, 18.0 + *i as f32 * 30.0, 84.0, 18.0], point));
            if self.edit_focus.is_some() {
                return Action::Consumed;
            }
        }
        if matches!(self.variant, Variant::IfConveyor | Variant::IfTransporter)
            && !self.machine_kind.is_empty()
            && self.machine_kind != "splitting"
        {
            for slot in 0..9 {
                if contains(
                    [
                        8.0 + (slot % 3) as f32 * 18.0,
                        18.0 + (slot / 3) as f32 * 18.0,
                        16.0,
                        16.0,
                    ],
                    point,
                ) {
                    self.machine_filter_slot = Some(slot);
                    self.edit_focus = Some(0);
                    return Action::Consumed;
                }
            }
        }
        if self.variant == Variant::L2Dissolve {
            for cell in 0..36 {
                if contains(
                    [
                        27.0 + (cell % 6) as f32 * 18.0,
                        18.0 + (cell / 6) as f32 * 18.0,
                        16.0,
                        16.0,
                    ],
                    point,
                ) {
                    return Action::Button(cell + 2);
                }
            }
        }
        if matches!(self.variant, Variant::L2Filtered | Variant::L2Recycle)
            && let Some(cell) = (0..36).find(|cell| {
                let (x, y) = l2_grid_cell(*cell);
                contains([x, y, 16.0, 16.0], point)
            })
        {
            if self.variant == Variant::L2Recycle {
                self.l2_toggle_recycle_selection(cell);
            }
            // AbstractScrollerMenu.clickMenuButton: cell + row * 6 must be below current_count.
            let index = cell as i32 + self.l2_row() * 6;
            return if index < l2_int(&self.data, 2) {
                Action::Button(cell as i32 + 2)
            } else {
                Action::Consumed
            };
        }
        if let Some((id, label, _)) = self
            .candidates
            .iter()
            .skip(self.candidate_offset)
            .take(6)
            .enumerate()
            .find_map(|(row, entry)| contains(Self::candidate_rect(row), point).then_some(entry))
        {
            let id = *id;
            let label = label.clone();
            self.selected_candidate = Some(id);
            return if self.variant == Variant::IronsScrollForge {
                let Some(pos) = self.pos else {
                    return Action::Consumed;
                };
                if !valid_resource(&label) {
                    return Action::Consumed;
                }
                Action::Send(IRONS_SELECT_SPELL_CHANNEL, scroll_forge_select(pos, &label))
            } else if matches!(
                self.variant,
                Variant::ChippedWorkbench | Variant::ApothAugmenting | Variant::ApothLibrary
            ) {
                Action::Consumed
            } else if self.variant == Variant::ApothGemCase {
                let Some(gem) = self.gem_ids.get(id as usize) else {
                    return Action::Consumed;
                };
                let mut w = Writer::new();
                w.string(gem);
                Action::Send("apotheosis:gem_case_select", w.data)
            } else {
                Action::Button(id)
            };
        }
        for (idx, &(act, _)) in self.buttons().iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                if act == "cprev" {
                    self.candidate_offset = self.candidate_offset.saturating_sub(6);
                    return Action::Consumed;
                }
                if act == "cnext" {
                    let count = if self.variant == Variant::PipezExtract {
                        self.pipe_filters.len()
                    } else {
                        self.candidates.len()
                    };
                    self.candidate_offset =
                        (self.candidate_offset + 6).min(count.saturating_sub(6));
                    return Action::Consumed;
                }
                if act == "dprev" {
                    self.detail_offset = self.detail_offset.saturating_sub(1);
                    return Action::Consumed;
                }
                if act == "dnext" {
                    self.detail_offset =
                        (self.detail_offset + 1).min(self.details.len().saturating_sub(10));
                    return Action::Consumed;
                }
                return match (self.variant, act) {
                    (Variant::ApothSalvage | Variant::ApothGemCutting, _) => Action::Button(0),
                    (Variant::ApothAugmenting, "upgrade" | "reroll") => {
                        if !self.affixes_validated { return Action::Consumed; }
                        let Some(index) = self.selected_candidate else {
                            return Action::Consumed;
                        };
                        Action::Button((index << 1) | i32::from(act == "reroll"))
                    }
                    (Variant::ApothGemCase, _) => {
                        if self.selected_candidate.is_none() {
                            return Action::Consumed;
                        }
                        let purity = match act {
                            "gem1" => 1,
                            "gem2" => 2,
                            "gem3" => 3,
                            "gem4" => 4,
                            "gem5" => 5,
                            _ => return Action::Consumed,
                        };
                        gem_case_upgrade(purity, false)
                    }
                    (Variant::ApothLibrary, _) => {
                        let Some(index) = self.selected_candidate else {
                            return Action::Consumed;
                        };
                        let button = index | if act == "extract_max" { i32::MIN } else { 0 };
                        let mut w = Writer::new();
                        w.i32(container_id);
                        w.i32(button);
                        Action::Send(PLACEBO_BUTTON_CLICK_CHANNEL, w.data)
                    }
                    (Variant::ApothEnchanting | Variant::ApothRavenEnchanting, "e0") => {
                        Action::Button(0)
                    }
                    (Variant::ApothEnchanting | Variant::ApothRavenEnchanting, "e1") => {
                        Action::Button(1)
                    }
                    (Variant::ApothEnchanting | Variant::ApothRavenEnchanting, "e2") => {
                        Action::Button(2)
                    }
                    (Variant::ApothRavenEnchanting, act) => {
                        let stat = if act.starts_with("eterna") {
                            0
                        } else if act.starts_with("quanta") {
                            1
                        } else {
                            2
                        };
                        self.raven_stats[stat] = (self.raven_stats[stat]
                            + if act.ends_with('+') { 1 } else { -1 })
                        .clamp(0, 100);
                        self.raven_stats_packet()
                    }
                    (Variant::IronsInscription, "inscribe")
                        if self.selected_candidate.is_some() =>
                    {
                        Action::Button(-1)
                    }
                    (Variant::IronsTransmog, "color") => {
                        self.edit_focus = Some(0);
                        Action::Consumed
                    }
                    (Variant::IronsTransmog, "transmog") if self.selected_candidate.is_some() => {
                        let text = self.edit_text[0].trim_start_matches('#');
                        let Ok(color) = i32::from_str_radix(text, 16) else {
                            return Action::Consumed;
                        };
                        if !(1..=0xffffff).contains(&color) {
                            return Action::Consumed;
                        }
                        Action::Button(-color)
                    }
                    (Variant::L2Dissolve, "up") => Action::Button(100),
                    (Variant::L2Dissolve, "down") => Action::Button(101),
                    (Variant::L2Filtered | Variant::L2Recycle, "up" | "down") => {
                        self.l2_scroll(act)
                    }
                    // RecycleMenu.clickMenuButton returns true for 50..52 on the client.
                    (Variant::L2Recycle, "recycle") => Action::Button(50),
                    (Variant::L2Recycle, "all") => Action::Button(51),
                    (Variant::L2Recycle, "none") => Action::Button(52),
                    // BaseContainerScreen.click only sends when the client menu accepts the id.
                    (Variant::L2Upgrade | Variant::L2Augment, _) => {
                        if self.button_enabled(act) {
                            Action::Button(0)
                        } else {
                            Action::Consumed
                        }
                    }
                    (Variant::ChippedWorkbench, "craft" | "craft_all") => {
                        let Some((_, _, Some(item))) = self
                            .candidates
                            .iter()
                            .find(|(id, _, _)| Some(*id) == self.selected_candidate)
                        else {
                            return Action::Consumed;
                        };
                        let action = Action::SendStack(
                            "chipped:craft",
                            Vec::new(),
                            Some(item.clone()),
                            vec![u8::from(act == "craft_all")],
                        );
                        // WorkbenchScreen.craft calls WorkbenchMenu.reset after sending.
                        self.chipped_input = None;
                        self.selected_candidate = None;
                        self.candidate_source.clear();
                        self.set_candidates(Vec::new());
                        action
                    }
                    (Variant::SolsAsterTable, "again") => {
                        Action::Send("solsrelicsystem:upgrade_again", Vec::new())
                    }
                    (Variant::SolsAsterTable, "pity0" | "pity1") => {
                        if let Some(preview) = &self.sols_preview
                            && preview.pity_pending
                            && preview.pity_count > 0
                        {
                            let i = usize::from(act == "pity1");
                            self.sols_pity[i] = (self.sols_pity[i] + 1) % preview.pity_count as i32;
                        }
                        Action::Consumed
                    }
                    (Variant::SolsAsterTable, "confirm" | "cancel" | "keep" | "revert") => {
                        self.sols_response(act)
                    }
                    (Variant::SuppCannon, "power+" | "power-") => {
                        self.cannon_power = if act == "power+" {
                            self.cannon_power.saturating_add(1).min(4)
                        } else {
                            self.cannon_power.saturating_sub(1).max(1)
                        };
                        Action::Consumed
                    }
                    (Variant::SuppCannon, "yaw+" | "yaw-" | "pitch+" | "pitch-") => {
                        let angle = if act.ends_with('+') {
                            5.0_f32.to_radians()
                        } else {
                            -5.0_f32.to_radians()
                        };
                        let (s, c) = (angle * 0.5).sin_cos();
                        let delta = if act.starts_with("yaw") {
                            [0.0, s, 0.0, c]
                        } else {
                            [s, 0.0, 0.0, c]
                        };
                        self.cannon_rotation = quat_mul(self.cannon_rotation, delta);
                        Action::Consumed
                    }
                    (Variant::SuppCannon, "capply" | "fire") => self.cannon_packet(act == "fire"),
                    (Variant::MahouMysticCode, act) => {
                        let mut w = Writer::new();
                        w.i32(match act {
                            "switch0" => 0,
                            "switch1" => 1,
                            "switch2" => 2,
                            _ => return Action::Consumed,
                        });
                        Action::Send(MAHOU_SWITCH_CHANNEL, w.data)
                    }
                    (Variant::SuppNoticeBoard, act) => {
                        match act {
                            "page_prev" => {
                                self.notice_page = self.notice_page.saturating_sub(1);
                                self.notice_line = 0;
                            }
                            "page_next" => {
                                self.notice_page = (self.notice_page + 1)
                                    .min(self.notice_pages.len().saturating_sub(1));
                                self.notice_line = 0;
                            }
                            "line_prev" => self.notice_line = self.notice_line.saturating_sub(1),
                            "line_next" => {
                                self.notice_line = (self.notice_line + 1)
                                    .min(self.notice_lines().len().saturating_sub(16))
                            }
                            _ => {}
                        }
                        Action::Consumed
                    }
                    (Variant::SuppTrappedPresent, _) => {
                        let Some(raw) = self.pos_raw else {
                            return Action::Ignored;
                        };
                        let mut w = Writer::new();
                        w.i64(raw);
                        w.bool(true);
                        Action::Send(SUPP_SET_TRAPPED_CHANNEL, w.data)
                    }
                    (Variant::PipezExtract, "filter_new" | "filter_edit" | "filter_remove") => {
                        let mut w = Writer::new();
                        if act == "filter_remove" {
                            let Some(filter) = self
                                .selected_filter
                                .and_then(|index| self.pipe_filters.get(index))
                            else {
                                return Action::Consumed;
                            };
                            w.uuid(filter.id);
                            w.i32(self.pipez_index);
                            return Action::Send("pipez:remove_filter", w.data);
                        }
                        let tag = if act == "filter_edit" {
                            let Some(tag) = self
                                .selected_filter
                                .and_then(|index| self.pipe_filters.get(index))
                                .and_then(PipeFilter::to_tag)
                            else {
                                return Action::Consumed;
                            };
                            tag
                        } else {
                            Tag::Compound(Default::default())
                        };
                        w.nbt(&tag);
                        w.i32(self.pipez_index);
                        Action::Send("pipez:edit_filter_message", w.data)
                    }
                    (Variant::PipezExtract, act) => {
                        let mut w = Writer::new();
                        w.i32(self.pipez_index);
                        let ch = match act {
                            "dist" => PIPEZ_CYCLE_DIST_CHANNEL,
                            "mode" => PIPEZ_CYCLE_FILTER_CHANNEL,
                            _ => PIPEZ_CYCLE_REDSTONE_CHANNEL,
                        };
                        Action::Send(ch, w.data)
                    }
                    (Variant::PipezFilter, "submit") => self.pipez_submit(),
                    (Variant::PipezFilter, "exact" | "invert" | "clear_nbt" | "clear_dest") => {
                        if let Some(filter) = &mut self.pipe_filter {
                            match act {
                                "exact" => filter.exact = !filter.exact,
                                "invert" => filter.invert = !filter.invert,
                                "clear_nbt" => {
                                    filter.metadata = None;
                                    self.edit_text[1].clear();
                                }
                                _ => {
                                    filter.destination = None;
                                    self.edit_text[2].clear();
                                }
                            }
                        }
                        Action::Consumed
                    }
                    (Variant::PipezFilter, "back") => {
                        let mut w = Writer::new();
                        w.i32(self.pipez_index);
                        Action::Send(PIPEZ_OPEN_EXTRACT_CHANNEL, w.data)
                    }
                    (Variant::IfConveyor | Variant::IfTransporter, act) => {
                        let mut tag = Tag::Compound(Default::default());
                        let id = match act {
                            "ratio+" => 0,
                            "ratio-" => 1,
                            "whitelist" => {
                                if matches!(self.machine_kind.as_str(), "bouncing" | "blinking") {
                                    10
                                } else {
                                    16
                                }
                            }
                            "option" => 17,
                            "horizontal+" => 11,
                            "horizontal-" => 12,
                            "vertical+" => 13,
                            "vertical-" => 14,
                            "amount+" | "amount-" => {
                                let Some(slot) = self.machine_filter_slot else {
                                    return Action::Consumed;
                                };
                                tag = Tag::compound([(
                                    "Amount",
                                    Tag::Int(if act == "amount+" { 1 } else { -1 }),
                                )]);
                                slot
                            }
                            "filter_set" => {
                                let Some(slot) = self.machine_filter_slot else {
                                    return Action::Consumed;
                                };
                                if !self.edit_text[0].is_empty() {
                                    if self.edit_text[0].starts_with('{') {
                                        let text = self.edit_text[0].trim();
                                        let Ok((parsed @ Tag::Compound(_), used)) =
                                            horizon_world::nbt::parse_snbt(text)
                                        else {
                                            return Action::Consumed;
                                        };
                                        if used != text.len() {
                                            return Action::Consumed;
                                        }
                                        tag = parsed;
                                    } else {
                                        if !valid_resource(&self.edit_text[0]) {
                                            return Action::Consumed;
                                        }
                                        tag = Tag::compound([
                                            ("id", Tag::String(self.edit_text[0].as_str().into())),
                                            ("count", Tag::Int(1)),
                                        ]);
                                    }
                                }
                                slot
                            }
                            _ => return Action::Consumed,
                        };
                        self.machine_packet(id, &tag)
                    }
                    // UncraftingScreen buttons send UncraftingGuiPacket(op) with writeInt.
                    (Variant::TfUncrafting, act) => {
                        let op = match act {
                            "uncraft_next" => 0,
                            "uncraft_prev" => 1,
                            "ingredient_next" => 2,
                            "ingredient_prev" => 3,
                            "recipe_next" => 4,
                            "recipe_prev" => 5,
                            _ => return Action::Consumed,
                        };
                        let mut w = Writer::new();
                        w.i32(op);
                        Action::Send(TF_SWITCH_UNCRAFTING_CHANNEL, w.data)
                    }
                    _ => Action::Ignored,
                };
            }
        }
        Action::Ignored
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "id": self.variant.id(),
            "own_slots": self.own_slots,
            "pos": self.pos,
            "target_entity": self.target_entity,
            "pipez_index": self.pipez_index,
            "chest_idx": self.chest_idx,
            "raven_stats": self.raven_stats,
            "preview": self.preview_label,
            "offers": self.trades.len(),
            "selected_trade": self.selected_trade,
            "selected_candidate": self.selected_candidate,
            "candidates": self.candidates.iter().map(|(id,label,_)|json!({"id":id,"label":label})).collect::<Vec<_>>(),
            "stats": self.enchanting_stats,
            "clues": self.clues,
            "clues_complete": self.clues_complete,
            "enchantment_info": self.enchantment_info,
            "reroll_affix": self.reroll_affix,
            "details": self.details,
            "phantom_active":self.phantom_active,
            "phantom_locked":self.phantom_locked,
            "phantom_lock_seconds":self.phantom_lock_seconds,
            "sols_config":self.sols_config,
            "cannon_rotation":self.cannon_rotation,
            "cannon_power":self.cannon_power,
            "machine_kind":self.machine_kind,
            "machine_state":self.machine_sync.as_ref().map(tag_to_json),
            "filter_slot":self.machine_filter_slot,
            "pipe_modes":self.pipe_modes,
            "pipe_types":self.pipe_types,
            "notice_pages":self.notice_pages,"notice_page":self.notice_page,"notice_line":self.notice_line,
            "pipe_filters":self.pipe_filters.iter().map(|f|json!({"id":f.id.to_string(),"item":f.item,"exact":f.exact,"invert":f.invert,"destination":f.destination})).collect::<Vec<_>>(),
            "uncrafting":{"costs":self.uncraft_config.costs,"flags":self.uncraft_config.flags,"recipes":self.uncraft_config.recipes,"recipe_whitelist":self.uncraft_config.recipe_whitelist,"namespaces":self.uncraft_config.namespaces,"namespace_whitelist":self.uncraft_config.namespace_whitelist},
        })
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        if self.variant == Variant::SuppRedMerchant {
            let rows = self
                .visible_trades()
                .enumerate()
                .map(|(row, (index, trade))| {
                    let [x, y, w, h] = Self::trade_rect(row);
                    Node {
                        id: format!("red-merchant-trade-{index}"),
                        kind: Kind::Button,
                        label: Some(format!("Trade {}", index + 1)),
                        rect: [ox + x, oy + y, w, h],
                        enabled: !trade.out_of_stock,
                    }
                });
            let controls = [
                (
                    "previous",
                    "Previous trade",
                    TRADE_PREV,
                    self.trade_offset > 0,
                ),
                (
                    "next",
                    "Next trade",
                    TRADE_NEXT,
                    self.trade_offset + VISIBLE_TRADES < self.trades.len(),
                ),
            ];
            return rows
                .chain(
                    controls
                        .into_iter()
                        .map(|(id, label, [x, y, w, h], enabled)| Node {
                            id: format!("red-merchant-{id}"),
                            kind: Kind::Button,
                            label: Some(label.into()),
                            rect: [ox + x, oy + y, w, h],
                            enabled,
                        }),
                )
                .collect();
        }
        let mut nodes: Vec<Node> = self
            .buttons()
            .iter()
            .enumerate()
            .map(|(idx, (id, label))| {
                let [x, y, w, h] = self.button_rect(idx);
                Node {
                    id: format!("{}-{id}", self.variant.id()),
                    kind: Kind::Button,
                    label: Some((*label).to_owned()),
                    rect: [ox + x, oy + y, w, h],
                    enabled: self.button_enabled(id),
                }
            })
            .collect();
        nodes.extend(
            self.candidates
                .iter()
                .skip(self.candidate_offset)
                .take(6)
                .enumerate()
                .map(|(row, (id, label, _))| {
                    let [x, y, w, h] = Self::candidate_rect(row);
                    Node {
                        id: format!("{}-candidate-{id}", self.variant.id()),
                        kind: Kind::Button,
                        label: Some(label.clone()),
                        rect: [ox + x, oy + y, w, h],
                        enabled: true,
                    }
                }),
        );
        if self.variant == Variant::PipezFilter {
            for (i, label) in ["Item or #tag", "Metadata SNBT", "Target x,y,z,side"]
                .into_iter()
                .enumerate()
            {
                nodes.push(Node {
                    id: format!("pipez-filter-field-{i}"),
                    kind: Kind::Button,
                    label: Some(format!("{label}: {}", self.edit_text[i])),
                    rect: [ox + 8.0, oy + 18.0 + i as f32 * 30.0, 84.0, 18.0],
                    enabled: true,
                });
            }
        }
        if self.variant == Variant::SolsAsterTable && self.phantom_enabled {
            for i in 0..2 {
                nodes.push(Node {
                    id: format!("aster-phantom-{i}"),
                    kind: Kind::Button,
                    label: Some(format!(
                        "Phantom {} ({})",
                        i + 1,
                        if self.phantom_active[i] {
                            "active"
                        } else {
                            "inactive"
                        }
                    )),
                    rect: [ox + 70.0 + i as f32 * 20.0, oy + 160.0, 18.0, 18.0],
                    enabled: !self.phantom_locked,
                });
            }
        }
        if matches!(self.variant, Variant::IfConveyor | Variant::IfTransporter)
            && !self.machine_kind.is_empty()
            && self.machine_kind != "splitting"
        {
            for slot in 0..9 {
                nodes.push(Node {
                    id: format!("machine-filter-{slot}"),
                    kind: Kind::Button,
                    label: Some(format!("Filter {}: item id or stack SNBT", slot + 1)),
                    rect: [
                        ox + 8.0 + (slot % 3) as f32 * 18.0,
                        oy + 18.0 + (slot / 3) as f32 * 18.0,
                        16.0,
                        16.0,
                    ],
                    enabled: true,
                });
            }
        }
        if self.variant == Variant::PipezExtract {
            for (index, name) in self.pipe_types.iter().enumerate() {
                nodes.push(Node {
                    id: format!("pipez-type-{index}"),
                    kind: Kind::Button,
                    label: Some(name.trim_start_matches("pipez:").into()),
                    rect: [ox + 182.0 + index as f32 * 42.0, oy + 132.0, 40.0, 15.0],
                    enabled: true,
                });
            }
            nodes.extend(
                self.pipe_filters
                    .iter()
                    .enumerate()
                    .skip(self.candidate_offset)
                    .take(6)
                    .enumerate()
                    .map(|(row, (index, filter))| {
                        let [x, y, w, h] = Self::candidate_rect(row);
                        Node {
                            id: format!("pipez-filter-{index}"),
                            kind: Kind::Button,
                            label: Some(if filter.item.is_empty() {
                                "Any item".into()
                            } else {
                                filter.item.clone()
                            }),
                            rect: [ox + x, oy + y, w, h],
                            enabled: true,
                        }
                    }),
            );
        }
        nodes
    }

    fn draw_labels(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        (title, inventory): (&str, &str),
        background_drawn: bool,
    ) {
        if matches!(
            self.variant,
            Variant::ApothAugmenting
                | Variant::ApothGemCutting
                | Variant::ApothSalvage
                | Variant::ApothGemCase
                | Variant::ApothLibrary
        ) {
            // AdventureContainerScreen, GemCaseScreen and EnchLibraryScreen
            // override renderLabels with an empty method.
            return;
        }
        if background_drawn && let Some((x, y)) = self.slot_position(9) {
            batch.text(atlas, inventory, ox + x, oy + y - 11.0, 0xff404040, false);
        }
        let heading = if title.is_empty() {
            self.variant.id()
        } else {
            title
        };
        batch.text(atlas, heading, ox + 8.0, oy + 6.0, 0xff404040, false);
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        origin @ (ox, oy): (f32, f32),
        labels: (&str, &str),
        cursor: (f32, f32),
        background_drawn: bool,
    ) {
        let (w, h) = self.variant.size();
        if !background_drawn {
            recessed_panel(batch, atlas, [ox, oy, w, h], 0xffc6c6c6);
        }
        self.draw_labels(batch, atlas, origin, labels, background_drawn);
        if self.variant == Variant::SuppNoticeBoard {
            let page = format!(
                "Page {}/{}",
                self.notice_page + usize::from(!self.notice_pages.is_empty()),
                self.notice_pages.len()
            );
            draw_side_text(batch, atlas, &page, (ox + 182.0, oy + 18.0), 0xff404040);
            for (line, text) in self
                .notice_lines()
                .iter()
                .skip(self.notice_line)
                .take(16)
                .enumerate()
            {
                draw_side_text(
                    batch,
                    atlas,
                    text,
                    (ox + 182.0, oy + 64.0 + line as f32 * 10.0),
                    0xff202020,
                );
            }
        }
        let point = (cursor.0 - ox, cursor.1 - oy);
        if self.variant == Variant::PipezExtract {
            for (index, name) in self.pipe_types.iter().enumerate() {
                let x = 182.0 + index as f32 * 42.0;
                recessed_panel(
                    batch,
                    atlas,
                    [ox + x, oy + 132.0, 40.0, 15.0],
                    if self.pipez_index == index as i32 {
                        0xffeeeeee
                    } else {
                        0xffaaaaaa
                    },
                );
                batch.text(
                    atlas,
                    name.trim_start_matches("pipez:"),
                    ox + x + 2.0,
                    oy + 136.0,
                    0xff404040,
                    false,
                );
            }
            for (row, (index, filter)) in self
                .pipe_filters
                .iter()
                .enumerate()
                .skip(self.candidate_offset)
                .take(6)
                .enumerate()
            {
                let [x, y, w, h] = Self::candidate_rect(row);
                recessed_panel(
                    batch,
                    atlas,
                    [ox + x, oy + y, w, h],
                    if self.selected_filter == Some(index) {
                        0xffeeeeee
                    } else {
                        0xffaaaaaa
                    },
                );
                let label = if filter.item.is_empty() {
                    "Any item"
                } else {
                    filter.item.as_str()
                };
                let label: String = label.chars().take(27).collect();
                batch.text(atlas, &label, ox + x + 3.0, oy + y + 4.0, 0xff404040, false);
            }
        }
        if let Some(preview) = &self.preview_label {
            batch.text(atlas, preview, ox + 166.0, oy + 100.0, 0xff404040, false);
        }
        if self.variant == Variant::SuppRedMerchant {
            for (row, (index, trade)) in self.visible_trades().enumerate() {
                let rect @ [x, y, tw, th] = Self::trade_rect(row);
                let fill = if trade.out_of_stock {
                    0xffa5a5a5
                } else if contains(rect, point) || self.selected_trade == Some(index) {
                    0xffeeeeee
                } else {
                    0xffbcbcbc
                };
                recessed_panel(batch, atlas, [ox + x, oy + y, tw, th], fill);
                let label = if trade.out_of_stock { "X" } else { ">" };
                batch.text(atlas, label, ox + x + 45.0, oy + y + 4.0, 0xff404040, false);
            }
            if self.trades.len() > VISIBLE_TRADES {
                for ([x, y, bw, bh], label) in [(TRADE_PREV, "Prev"), (TRADE_NEXT, "Next")] {
                    recessed_panel(batch, atlas, [ox + x, oy + y, bw, bh], 0xffaaaaaa);
                    batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, 0xff202020, false);
                }
            }
        }
        for (idx, (_, label)) in self.buttons().iter().enumerate() {
            let rect @ [x, y, bw, bh] = self.button_rect(idx);
            let fill = if contains(rect, point) {
                0xffeeeeee
            } else {
                0xffaaaaaa
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, bw, bh], fill);
            // Java-sized icon buttons are too narrow for a caption; show its first glyph.
            let label: &str = label;
            let caption = if bw < 24.0 {
                label
                    .get(..label.chars().next().map_or(0, char::len_utf8))
                    .unwrap_or("")
            } else {
                label
            };
            batch.text(
                atlas,
                caption,
                ox + x + 4.0,
                oy + y + 3.0,
                0xff202020,
                false,
            );
        }
        for (row, (id, label, item)) in self
            .candidates
            .iter()
            .skip(self.candidate_offset)
            .take(6)
            .enumerate()
        {
            let [x, y, w, h] = Self::candidate_rect(row);
            recessed_panel(
                batch,
                atlas,
                [ox + x, oy + y, w, h],
                if Some(*id) == self.selected_candidate {
                    0xffeeeeee
                } else {
                    0xffaaaaaa
                },
            );
            let label: String = label
                .chars()
                .take(if item.is_some() { 23 } else { 26 })
                .collect();
            batch.text(
                atlas,
                &label,
                ox + x + if item.is_some() { 20.0 } else { 3.0 },
                oy + y + 4.0,
                0xff202020,
                false,
            );
        }
        let (dx, dy) = if self.variant == Variant::SolsAsterTable {
            (8.0, 20.0)
        } else if self.variant == Variant::IfTransporter {
            // Below the five transporter buttons; the player rows start at y 84.
            (202.0, 110.0)
        } else if self.variant == Variant::IfConveyor {
            (8.0, 100.0)
        } else if self.variant == Variant::SuppCannon {
            (8.0, 75.0)
        } else if self.variant == Variant::PipezExtract {
            (182.0, 152.0)
        } else if self.variant == Variant::PipezFilter {
            (182.0, 130.0)
        } else if self.variant == Variant::ApothAugmenting {
            // The reroll result sits below the candidate rows.
            (182.0, 132.0)
        } else {
            (182.0, 80.0)
        };
        for (line, text) in self
            .details
            .iter()
            .skip(self.detail_offset)
            .take(10)
            .enumerate()
        {
            let text: String = text
                .chars()
                .take(if self.variant == Variant::SolsAsterTable {
                    33
                } else {
                    27
                })
                .collect();
            let (x, y) = (ox + dx, oy + dy + line as f32 * 12.0);
            if self.variant == Variant::ApothAugmenting {
                draw_side_text(batch, atlas, &text, (x, y), 0xff404040);
            } else {
                batch.text(atlas, &text, x, y, 0xff404040, false);
            }
        }
        if self.enchanting() {
            for slot in 0..3 {
                let text = format!(
                    "{}: {}{}",
                    slot + 1,
                    self.clues[slot]
                        .iter()
                        .map(|(id, level)| format!("{id}:{level}"))
                        .collect::<Vec<_>>()
                        .join(","),
                    if self.clues_complete[slot] {
                        " (all)"
                    } else {
                        ""
                    }
                );
                batch.text(
                    atlas,
                    &text,
                    ox + 182.0,
                    oy + 120.0 + slot as f32 * 12.0,
                    0xff404040,
                    false,
                );
            }
        }
        if self.variant == Variant::PipezFilter {
            for (i, label) in ["Item/#tag", "NBT SNBT", "x,y,z,side"]
                .into_iter()
                .enumerate()
            {
                let y = 18.0 + i as f32 * 30.0;
                recessed_panel(
                    batch,
                    atlas,
                    [ox + 8.0, oy + y, 84.0, 18.0],
                    if self.edit_focus == Some(i) {
                        0xffeeeeee
                    } else {
                        0xffaaaaaa
                    },
                );
                let text: String = self.edit_text[i]
                    .chars()
                    .rev()
                    .take(13)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                batch.text(atlas, &text, ox + 10.0, oy + y + 4.0, 0xff202020, false);
                batch.text(atlas, label, ox + 8.0, oy + y - 8.0, 0xff404040, false);
            }
            if let Some(filter) = &self.pipe_filter {
                let text = format!("Exact:{} Invert:{}", filter.exact, filter.invert);
                batch.text(atlas, &text, ox + 8.0, oy + 113.0, 0xff404040, false);
            }
        }
        if self.variant == Variant::SolsAsterTable && self.phantom_enabled {
            for i in 0..2 {
                recessed_panel(
                    batch,
                    atlas,
                    [ox + 70.0 + i as f32 * 20.0, oy + 160.0, 18.0, 18.0],
                    if self.phantom_active[i] {
                        0xffaaddaa
                    } else {
                        0xff999999
                    },
                );
            }
            let text = if self.phantom_locked {
                format!("Combat lock: {}s", self.phantom_lock_seconds)
            } else {
                format!("Pity {}, {}", self.sols_pity[0] + 1, self.sols_pity[1] + 1)
            };
            batch.text(atlas, &text, ox + 8.0, oy + 148.0, 0xff404040, false);
        }
        if matches!(self.variant, Variant::IfConveyor | Variant::IfTransporter)
            && !self.machine_kind.is_empty()
            && self.machine_kind != "splitting"
        {
            for slot in 0..9 {
                let x = 8.0 + (slot % 3) as f32 * 18.0;
                let y = 18.0 + (slot / 3) as f32 * 18.0;
                recessed_panel(
                    batch,
                    atlas,
                    [ox + x, oy + y, 16.0, 16.0],
                    if self.machine_filter_slot == Some(slot) {
                        0xffeeeeee
                    } else {
                        0xffaaaaaa
                    },
                );
                batch.text(
                    atlas,
                    &(slot + 1).to_string(),
                    ox + x + 4.0,
                    oy + y + 4.0,
                    0xff404040,
                    false,
                );
            }
            let text: String = self.edit_text[0]
                .chars()
                .rev()
                .take(27)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let text_y = if self.variant == Variant::IfTransporter {
                72.0
            } else {
                82.0
            };
            batch.text(atlas, &text, ox + 8.0, oy + text_y, 0xff404040, false);
        }
    }
}

fn draw_side_text(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    text: &str,
    (x, y): (f32, f32),
    color: u32,
) {
    if text.trim().is_empty() {
        return;
    }
    let width = HudBatch::text_width(atlas, text);
    recessed_panel(batch, atlas, [x - 2.0, y - 1.0, width + 4.0, 10.0], 0xffc6c6c6);
    batch.text(atlas, text, x, y, color, false);
}

// AbstractScrollerMenu grid in the "filtered" and "recycle" menu_layout: 6x6 from (26, 17).
fn l2_grid_cell(cell: usize) -> (f32, f32) {
    (
        26.0 + (cell % 6) as f32 * 18.0,
        17.0 + (cell / 6) as f32 * 18.0,
    )
}

// l2core IntDataSlot: the high half is the first DataSlot, the low half the second.
fn l2_int(data: &[i32], first: usize) -> i32 {
    let high = data.get(first).copied().unwrap_or(0);
    let low = data.get(first + 1).copied().unwrap_or(0);
    (high << 16) | (low & 0xffff)
}

// Placebo ButtonClickPayload is a single VAR_INT. GemCaseScreen.tryUpgrade sends the target
// purity ordinal, ORed with 0x1000 while shift is held.
fn gem_case_upgrade(purity: i32, shift: bool) -> Action {
    let mut w = Writer::new();
    w.varint(purity | if shift { 0x1000 } else { 0 });
    Action::Send(PLACEBO_BUTTON_CLICK_CHANNEL, w.data)
}

// ScrollForgeSelectSpellPacket.write: x, y and z as ints, then writeUtf(spellId).
fn scroll_forge_select(pos: [i32; 3], spell: &str) -> Vec<u8> {
    let mut w = Writer::new();
    for coord in pos {
        w.i32(coord);
    }
    w.string(spell);
    w.data
}

fn finish(r: &Reader) -> Result<()> {
    if r.remaining() == 0 {
        Ok(())
    } else {
        Err(Error::new("trailing menu payload bytes"))
    }
}

pub(super) fn pipe_types_for_block(block: &str, has_mekanism: bool) -> &'static [&'static str] {
    match block {
        "pipez:item_pipe" => &["pipez:item"],
        "pipez:fluid_pipe" => &["pipez:fluid"],
        "pipez:energy_pipe" => &["pipez:energy"],
        "pipez:gas_pipe" => &["pipez:gas"],
        // Gas is the optional final entry when Mekanism is installed.
        "pipez:universal_pipe" if has_mekanism => {
            &["pipez:item", "pipez:fluid", "pipez:energy", "pipez:gas"]
        }
        "pipez:universal_pipe" => &["pipez:item", "pipez:fluid", "pipez:energy"],
        _ => &[],
    }
}

pub(super) fn chipped_results(
    root: &std::path::Path,
    item_tags: &std::collections::HashMap<String, std::collections::HashSet<String>>,
    selected: &str,
) -> Vec<String> {
    let folder = root.join("data/chipped/recipe");
    let Ok(entries) = horizon_world::content_view::read_dir(folder) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    for path in paths {
        let Ok(text) = horizon_world::content_view::read_to_string(path) else {
            continue;
        };
        let Ok(recipe) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if recipe.get("type").and_then(Value::as_str) != Some("chipped:workbench") {
            continue;
        }
        let Some(ingredients) = recipe.get("ingredients").and_then(Value::as_array) else {
            continue;
        };
        let mut results = Vec::new();
        for ingredient in ingredients {
            let mut items = ingredient_items(ingredient, item_tags);
            if items.iter().any(|item| item == selected) {
                results.append(&mut items);
            }
        }
        if !results.is_empty() {
            results.sort();
            results.dedup();
            return results;
        }
    }
    Vec::new()
}

fn ingredient_items(
    ingredient: &Value,
    tags: &std::collections::HashMap<String, std::collections::HashSet<String>>,
) -> Vec<String> {
    if let Some(item) = ingredient.get("item").and_then(Value::as_str) {
        return vec![item.to_owned()];
    }
    if let Some(tag) = ingredient.get("tag").and_then(Value::as_str) {
        return tags
            .get(tag)
            .map(|items| items.iter().cloned().collect())
            .unwrap_or_default();
    }
    if let Some(entries) = ingredient.as_array() {
        return entries
            .iter()
            .flat_map(|entry| ingredient_items(entry, tags))
            .collect();
    }
    Vec::new()
}

fn finite_f32(r: &mut Reader) -> Result<f32> {
    let v = r.f32()?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(Error::new("non-finite menu value"))
    }
}

fn finite_f64(r: &mut Reader) -> Result<f64> {
    let v = r.f64()?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(Error::new("non-finite menu value"))
    }
}

fn registered_holder(r: &mut Reader) -> Result<i32> {
    let id = r.varint()?;
    if id > 0 {
        Ok(id - 1)
    } else {
        Err(Error::new("inline or invalid enchanting holder"))
    }
}

fn read_power(r: &mut Reader) -> Result<Value> {
    Ok(match r.u8()? {
        0 => json!({"default_min":registered_holder(r)?}),
        1 => json!({"default_max":true}),
        2 => json!({"expression":r.string(32767)?}),
        _ => return Err(Error::new("invalid enchanting power function")),
    })
}

fn read_target(r: &mut Reader) -> Result<(Option<i64>, Option<i32>)> {
    if r.bool()? {
        Ok((Some(r.i64()?), None))
    } else {
        Ok((None, Some(r.varint()?)))
    }
}

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn read_sols_stat(r: &mut Reader, ascension: bool) -> Result<String> {
    let name = r.string(32)?;
    let icon = r.string(8)?;
    let value = finite_f64(r)?;
    let upgrades = r.i32()?;
    let main = ascension && r.bool()?;
    Ok(format!(
        "{icon} {name}: {value:.2} +{upgrades}{}",
        if main { " main" } else { "" }
    ))
}

fn read_sols_stats(
    r: &mut Reader,
    lines: &mut Vec<String>,
    label: &str,
    ascension: bool,
) -> Result<usize> {
    let count = r.count(64)?;
    for _ in 0..count {
        lines.push(format!("{label} {}", read_sols_stat(r, ascension)?));
    }
    Ok(count)
}

fn read_sols_preview(channel: &str, r: &mut Reader) -> Result<(String, SolsPreview)> {
    let channel = match channel {
        SOLS_MILESTONE_CHANNEL => SOLS_MILESTONE_CHANNEL,
        SOLS_CORE_PREVIEW_CHANNEL => SOLS_CORE_PREVIEW_CHANNEL,
        SOLS_REROLL_PREVIEW_CHANNEL => SOLS_REROLL_PREVIEW_CHANNEL,
        SOLS_REROLL_RESULT_CHANNEL => SOLS_REROLL_RESULT_CHANNEL,
        SOLS_RECYCLE_PREVIEW_CHANNEL => SOLS_RECYCLE_PREVIEW_CHANNEL,
        SOLS_ASCENSION_PREVIEW_CHANNEL => SOLS_ASCENSION_PREVIEW_CHANNEL,
        SOLS_ASCENSION_RESULT_CHANNEL => SOLS_ASCENSION_RESULT_CHANNEL,
        _ => return Err(Error::new("unknown Sols preview")),
    };
    let success = if matches!(
        channel,
        SOLS_REROLL_RESULT_CHANNEL | SOLS_ASCENSION_RESULT_CHANNEL
    ) {
        r.bool()?
    } else {
        true
    };
    let name = comp_text(&tag_to_json(&r.nbt()?)).resolve_legacy().plain();
    let mut lines = Vec::new();
    let mut pity_count = 0;
    let mut pity_pending = false;
    match channel {
        SOLS_CORE_PREVIEW_CHANNEL => {
            let color = r.i32()?;
            let current = r.i32()?;
            let next = r.i32()?;
            let max = r.i32()?;
            let stat = r.string(32)?;
            let icon = r.string(8)?;
            let before = finite_f64(r)?;
            let after = finite_f64(r)?;
            let cost = r.i32()?;
            let xp = r.i32()?;
            let milestones = r.i32()?;
            let again = r.bool()?;
            lines.push(format!("Level {current} -> {next}/{max}"));
            lines.push(format!("{icon} {stat}: {before:.2} -> {after:.2}"));
            lines.push(format!("Cores {cost} XP {xp} milestones {milestones}"));
            lines.push(format!("Color {color:x} More {again}"));
            read_sols_stats(r, &mut lines, "", false)?;
        }
        SOLS_REROLL_PREVIEW_CHANNEL | SOLS_REROLL_RESULT_CHANNEL => {
            let color = r.i32()?;
            let stat = r.string(32)?;
            let icon = r.string(8)?;
            let value = finite_f64(r)?;
            let level = r.i32()?;
            let max = r.i32()?;
            let rerolls = r.i32()?;
            pity_pending = r.bool()?;
            lines.push(format!("Level {level}/{max} Rerolls {rerolls}"));
            lines.push(format!("{icon} {stat}: {value:.2} color {color:x}"));
            if channel == SOLS_REROLL_PREVIEW_CHANNEL {
                let bonus = r.varint()?;
                lines.push(format!("Pity {pity_pending} bonus {bonus}"));
                pity_count = read_sols_stats(r, &mut lines, "", false)?;
            } else {
                let message = r.string(256)?;
                lines.push(message);
                read_sols_stats(r, &mut lines, "Old", false)?;
                read_sols_stats(r, &mut lines, "New", false)?;
            }
        }
        SOLS_RECYCLE_PREVIEW_CHANNEL => {
            let target = r.string(32)?;
            let color = r.i32()?;
            let rarity = r.string(32)?;
            let level = r.i32()?;
            let max = r.i32()?;
            let stat = r.string(32)?;
            let icon = r.string(8)?;
            let value = finite_f64(r)?;
            lines.push(format!("{target} {rarity} {color:x}"));
            lines.push(format!("Level {level}/{max} {icon} {stat} {value:.2}"));
            read_sols_stats(r, &mut lines, "", false)?;
            let returned = r.i32()?;
            let rerolls = r.i32()?;
            lines.push(format!("Return {returned} cores; rerolls {rerolls}"));
        }
        SOLS_ASCENSION_PREVIEW_CHANNEL | SOLS_ASCENSION_RESULT_CHANNEL => {
            let source = r.string(32)?;
            let source_color = r.i32()?;
            let target = r.string(32)?;
            let target_color = r.i32()?;
            lines.push(format!("{source} -> {target}"));
            lines.push(format!("Colors {source_color:x} -> {target_color:x}"));
            if channel == SOLS_ASCENSION_PREVIEW_CHANNEL {
                let level = r.i32()?;
                let max = r.i32()?;
                let core = r.i32()?;
                lines.push(format!("Level {level}/{max} Core {core}"));
                read_sols_stats(r, &mut lines, "Before", true)?;
                read_sols_stats(r, &mut lines, "After", true)?;
            } else {
                let core = r.i32()?;
                let message = r.string(256)?;
                lines.push(format!("Core {core} {message}"));
            }
        }
        SOLS_MILESTONE_CHANNEL => {
            let color = r.i32()?;
            let again = r.bool()?;
            let level = r.i32()?;
            let max = r.i32()?;
            lines.push(format!("Level {level}/{max} More {again} Color {color:x}"));
            let count = r.count(64)?;
            for _ in 0..count {
                let before = r.i32()?;
                let after = r.i32()?;
                lines.push(format!("Milestone {before} -> {after}"));
                read_sols_stats(r, &mut lines, "Before", false)?;
                read_sols_stats(r, &mut lines, "After", false)?;
                let added = r.i32()?;
                let capped = r.bool()?;
                lines.push(format!("Added {added} Capped {capped}"));
            }
        }
        _ => unreachable!(),
    }
    Ok((
        name,
        SolsPreview {
            channel,
            lines,
            pity_count,
            pity_pending,
            success,
        },
    ))
}

#[cfg(test)]
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    Some(tests::extra_for(Variant::from_id(id)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;

    fn assert_wide_menu_backdrop(id: &str, sprite: &str, (width, height): (f32, f32)) {
        let variant = Variant::from_id(id).unwrap();
        let mut state = State::open(id, &extra_for(variant)).unwrap().unwrap();
        let mut atlas = HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
            .unwrap();
        let origin @ (ox, oy) = (10.0, 20.0);
        let size = variant.size();
        let slots: Vec<_> = (0..state.wire_slot_count())
            .filter_map(|wire| state.incoming_slot(wire))
            .filter_map(|slot| state.slot_position(slot))
            .collect();
        let mut fallback = HudBatch::new([1280, 720]);
        assert!(super::super::screen_background::draw(
            &mut fallback,
            &atlas,
            origin,
            size,
            id,
            || slots.iter().copied(),
        ));
        assert_eq!(fallback.vertices[0].pos, [ox, oy]);
        assert_eq!(fallback.vertices[2].pos, [ox + width, oy + height]);
        assert_eq!(fallback.vertices.len(), 12 + slots.len() * 18);

        let sample = atlas.sprites["horizon/map0"];
        atlas.sprites.insert(sprite.into(), sample);
        for populated in [false, true] {
            if populated {
                if variant == Variant::SuppNoticeBoard {
                    state.set_notice_pages(vec!["First line\n\nThird line".into()]);
                } else {
                    state.set_candidates(
                        (0..8).map(|i| (i, format!("Choice {i}"), None)).collect(),
                    );
                    state.candidate_offset = 2;
                    state.selected_candidate = Some(2);
                    if variant == Variant::ApothAugmenting {
                        state.details = vec!["New affix: example".into()];
                    }
                }
            }

            let mut batch = HudBatch::new([1280, 720]);
            let drawn = super::super::screen_background::draw(
                &mut batch,
                &atlas,
                origin,
                size,
                id,
                || slots.iter().copied(),
            );
            assert!(drawn);
            assert_eq!(
                batch.vertices.len(),
                6,
                "{id}: the Java texture is the entire backdrop"
            );
            assert_eq!(batch.vertices[0].pos, [ox, oy]);
            assert_eq!(batch.vertices[2].pos, [ox + width, oy + height]);

            state.draw(
                &mut batch,
                &atlas,
                origin,
                ("Title", "Inventory"),
                origin,
                drawn,
            );

            let text_bounds = |text: &str, y: f32| {
                [180.0, y - 1.0, HudBatch::text_width(&atlas, text) + 4.0, 10.0]
            };
            let mut expected = Vec::new();
            if variant == Variant::SuppNoticeBoard {
                expected.push(text_bounds(if populated { "Page 1/1" } else { "Page 0/0" }, 18.0));
                if populated {
                    expected.push(text_bounds("First line", 64.0));
                    expected.push(text_bounds("Third line", 84.0));
                }
            }
            for (index, &(action, _)) in state.buttons().iter().enumerate() {
                let rect @ [x, y, w, h] = state.button_rect(index);
                let center = (x + w / 2.0, y + h / 2.0);
                assert!(contains([0.0, 0.0, size.0, size.1], center));
                let needs_selection =
                    variant == Variant::IronsInscription && action == "inscribe" && !populated;
                assert_eq!(
                    matches!(state.clone().click(center, 0, 1), Action::Ignored),
                    needs_selection,
                    "{id} button {action} hit test"
                );
                expected.push(rect);
            }
            if populated && variant != Variant::SuppNoticeBoard {
                expected.extend((0..6).map(State::candidate_rect));
                if variant == Variant::ApothAugmenting {
                    expected.push(text_bounds("New affix: example", 132.0));
                }
            }

            // Compare the actual outer quads of the drawn control panels with their bounds.
            let actual: Vec<_> = batch.vertices[6..]
                .chunks_exact(6)
                .filter(|quad| quad[0].color == 0xff515151)
                .map(|quad| (quad[0].pos, quad[2].pos))
                .collect();
            let expected: Vec<_> = expected
                .into_iter()
                .map(|[x, y, w, h]| ([ox + x, oy + y], [ox + x + w, oy + y + h]))
                .collect();
            assert_eq!(actual, expected, "{id}, populated={populated}");
        }
    }

    #[test]
    fn augmenting_backdrop_matches_java_and_control_bounds() {
        // AugmentingScreen.renderBg.
        assert_wide_menu_backdrop(
            "apotheosis:augmenting",
            "apotheosis:gui/augmenting",
            (176.0, 222.0),
        );
    }

    #[test]
    fn enchantment_library_backdrop_matches_java_and_control_bounds() {
        // EnchLibraryScreen.renderBg.
        assert_wide_menu_backdrop(
            "apothic_enchanting:library",
            "apothic_enchanting:gui/library",
            (176.0, 230.0),
        );
    }

    #[test]
    fn chipped_workbench_backdrop_matches_java_and_control_bounds() {
        // WorkbenchScreen.renderBg.
        assert_wide_menu_backdrop(
            "chipped:workbench",
            "chipped:gui/container/workbench",
            (256.0, 256.0),
        );
    }

    #[test]
    fn inscription_table_backdrop_matches_java_and_control_bounds() {
        // InscriptionTableScreen.renderBg.
        assert_wide_menu_backdrop(
            "irons_spellbooks:inscription_table_menu",
            "irons_spellbooks:gui/inscription_table",
            (256.0, 166.0),
        );
    }

    #[test]
    fn scroll_forge_backdrop_matches_java_and_control_bounds() {
        // ScrollForgeScreen.renderBg.
        assert_wide_menu_backdrop(
            "irons_spellbooks:scroll_forge_menu",
            "irons_spellbooks:gui/scroll_forge",
            (218.0, 166.0),
        );
    }

    #[test]
    fn notice_board_backdrop_matches_java_and_control_bounds() {
        // NoticeBoardScreen.renderBg.
        assert_wide_menu_backdrop(
            "supplementaries:notice_board",
            "supplementaries:gui/notice_board_gui",
            (176.0, 166.0),
        );
    }

    #[test]
    fn apotheosis_and_library_labels_match_java_empty_render_labels() {
        let atlas = HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets"))
            .unwrap();
        for id in [
            // AugmentingScreen, GemCuttingScreen and SalvagingScreen inherit the empty
            // AdventureContainerScreen.renderLabels.
            "apotheosis:augmenting",
            "apotheosis:gem_cutting",
            "apotheosis:salvage",
            // GemCaseScreen.renderLabels and EnchLibraryScreen.renderLabels return immediately.
            "apotheosis:gem_case",
            "apothic_enchanting:library",
        ] {
            let state = State::open(id, &[]).unwrap().unwrap();
            for background_drawn in [false, true] {
                let mut batch = HudBatch::new([1280, 720]);
                state.draw_labels(
                    &mut batch,
                    &atlas,
                    (10.0, 20.0),
                    ("Title", "Inventory"),
                    background_drawn,
                );
                assert!(batch.vertices.is_empty(), "{id} should emit no label glyphs");
            }
        }
    }

    #[test]
    fn remaining_catalogues_use_actual_affix_and_enchantment_identity() {
        let mut state = State::open("apotheosis:augmenting", &[]).unwrap().unwrap();
        let mut affixes = Writer::new();
        affixes.varint(2);
        affixes.string("aaa:z");
        affixes.f32(0.25);
        affixes.string("zzz:a");
        affixes.f32(0.5);
        state.set_affixes_component(&affixes.data).unwrap();
        state.affixes_validated = true;
        assert_eq!(state.candidates[0].1, "zzz:a 0.50");
        assert!(matches!(state.click((184.0, 38.0), 0, 9), Action::Consumed));
        let rect = state.button_rect(1);
        assert!(matches!(
            state.click((rect[0] + 1.0, rect[1] + 1.0), 0, 9),
            Action::Button(3)
        ));
        let mut library = State::open("apothic_enchanting:library", &[])
            .unwrap()
            .unwrap();
        library.set_library_tag(
            &Tag::compound([
                (
                    "points",
                    Tag::compound([("minecraft:mending", Tag::Int(16))]),
                ),
                (
                    "levels",
                    Tag::compound([("minecraft:mending", Tag::Int(1))]),
                ),
            ]),
            &[(7, "minecraft:mending".into())],
        );
        library.click((184.0, 20.0), 0, 9);
        let rect = library.button_rect(1);
        let Action::Send(channel, bytes) = library.click((rect[0] + 1.0, rect[1] + 1.0), 0, 9)
        else {
            panic!("expected max extract");
        };
        assert_eq!(channel, PLACEBO_BUTTON_CLICK_CHANNEL);
        let mut r = Reader::new(&bytes);
        assert_eq!(r.i32().unwrap(), 9);
        assert_eq!(r.i32().unwrap(), i32::MIN | 7);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn cannon_close_releases_once_and_mahou_selects_actual_third_slot() {
        let mut cannon = State::open("supplementaries:cannon", &extra_for(Variant::SuppCannon))
            .unwrap()
            .unwrap();
        let Action::Send(channel, bytes) = cannon.close_action() else {
            panic!("expected release");
        };
        assert_eq!(channel, SUPP_SYNC_CANNON_CHANNEL);
        let mut r = Reader::new(&bytes);
        for _ in 0..4 {
            r.f32().unwrap();
        }
        r.u8().unwrap();
        assert!(!r.bool().unwrap());
        assert!(r.bool().unwrap());
        assert!(!r.bool().unwrap());
        assert!(matches!(cannon.close_action(), Action::Ignored));
        let mut mahou = State::open("mahoutsukai:mystic_code_inventory", &[])
            .unwrap()
            .unwrap();
        let rect = mahou.button_rect(2);
        let Action::Send(channel, bytes) = mahou.click((rect[0] + 1.0, rect[1] + 1.0), 0, 2) else {
            panic!("expected actual slot");
        };
        assert_eq!(channel, MAHOU_SWITCH_CHANNEL);
        assert_eq!(bytes, 2_i32.to_be_bytes());
        assert_eq!(mahou.slot_position(302), Some((116.0, 20.0)));
    }

    #[test]
    fn notice_pages_keep_long_documents_and_reset_on_replacement() {
        let mut board = State::open(
            "supplementaries:notice_board",
            &extra_for(Variant::SuppNoticeBoard),
        )
        .unwrap()
        .unwrap();
        board.set_notice_pages(vec!["x".repeat(900), "Second page".into()]);
        assert_eq!(
            board.notice_lines().iter().map(String::len).sum::<usize>(),
            900
        );
        let rect = board.button_rect(1);
        board.click((rect[0] + 1.0, rect[1] + 1.0), 0, 1);
        assert_eq!(board.notice_lines(), vec!["Second page"]);
        board.set_notice_pages(Vec::new());
        assert_eq!(board.notice_page, 0);
        assert!(board.notice_lines().is_empty());
    }

    #[test]
    fn cannon_apply_and_fire_preserve_the_current_controller() {
        let state = State::open("supplementaries:cannon", &extra_for(Variant::SuppCannon))
            .unwrap()
            .unwrap();
        for ignite in [false, true] {
            let Action::Send(channel, bytes) = state.cannon_packet(ignite) else {
                panic!("expected cannon control packet");
            };
            assert_eq!(channel, SUPP_SYNC_CANNON_CHANNEL);
            let mut r = Reader::new(&bytes);
            for _ in 0..4 {
                r.f32().unwrap();
            }
            assert_eq!(r.u8().unwrap(), 1);
            assert_eq!(r.bool().unwrap(), ignite);
            assert!(
                !r.bool().unwrap(),
                "Apply and Fire must not release the cannon controller"
            );
            assert!(!r.bool().unwrap());
            assert!(r.bool().unwrap());
            assert_eq!(r.i64().unwrap(), pack_block_pos([2, 65, 2]));
            assert!(!r.bool().unwrap());
            assert_eq!(r.remaining(), 0);
        }
    }

    #[test]
    fn pipez_upgrade_components_select_actual_type_and_catalogue_identity() {
        let mut state = State::open("pipez:extract", &extra_for(Variant::PipezExtract))
            .unwrap()
            .unwrap();
        state.pipez_index = -1;
        let mut item = Writer::new();
        item.bytes(&[0, 3, 2]);
        item.varint(0);
        let mut fluid = Writer::new();
        fluid.bytes(&[1, 0, 1]);
        fluid.varint(2);
        for (id, name) in [(47, "minecraft:water"), (71, "minecraft:lava")] {
            fluid.uuid(id);
            fluid.bool(true);
            fluid.bool(true);
            fluid.string(name);
            fluid.bool(false);
            fluid.bool(false);
            fluid.bool(false);
            fluid.bool(false);
        }
        state
            .pipez_components(
                "pipez:universal_pipe",
                &[
                    ("pipez:item".into(), item.data),
                    ("pipez:fluid".into(), fluid.data),
                ],
                false,
            )
            .unwrap();
        assert_eq!(state.pipez_index, 1);
        assert_eq!(state.pipe_types.len(), 3);
        assert_eq!(state.pipe_filters.len(), 2);
        state.click((184.0, 38.0), 0, 3);
        let rect = state.button_rect(5);
        let Action::Send(channel, bytes) = state.click((rect[0] + 1.0, rect[1] + 1.0), 0, 3) else {
            panic!("expected selected filter removal");
        };
        assert_eq!(channel, "pipez:remove_filter");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.uuid().unwrap(), 71);
        assert_eq!(r.i32().unwrap(), 1);
        assert_eq!(r.remaining(), 0);
        let Action::Send(channel, bytes) = state.click((268.0, 134.0), 0, 3) else {
            panic!("expected energy tab");
        };
        assert_eq!(channel, PIPEZ_OPEN_EXTRACT_CHANNEL);
        assert_eq!(Reader::new(&bytes).i32().unwrap(), 2);
        assert!(state.set_pipez_data(&[2, 0, 2, 0], true).is_err());
        assert_eq!(state.pipe_filters.len(), 2);
        assert!(pipe_types_for_block("minecraft:chest", true).is_empty());
    }

    #[test]
    fn transmog_removal_requires_real_selection_and_does_not_overlap_armor() {
        let mut state = State::open("irons_lib:transmog_menu", &[])
            .unwrap()
            .unwrap();
        let rect = state.button_rect(0);
        assert!(matches!(
            state.click((rect[0] + 1.0, rect[1] + 1.0), 0, 2),
            Action::Ignored
        ));
        assert!(matches!(
            state.click((184.0, 20.0), 0, 2),
            Action::Button(0)
        ));
        assert!(matches!(
            state.click((rect[0] + 1.0, rect[1] + 1.0), 0, 2),
            Action::Button(-0xffffff)
        ));
        assert_eq!(state.slot_position(300), Some((33.0, 54.0)));
        for armor in 500..=503 {
            let (x, y) = state.slot_position(armor).unwrap();
            assert!(!contains(rect, (x + 8.0, y + 8.0)));
        }
    }

    #[test]
    fn l2_dissolve_uses_clicked_server_grid_cell_and_source_geometry() {
        let mut state = State::open("l2artifacts:dissolve", &extra_for(Variant::L2Dissolve))
            .unwrap()
            .unwrap();
        assert_eq!(state.slot_position(302), Some((27.0, 18.0)));
        assert_eq!(state.slot_position(337), Some((117.0, 108.0)));
        assert!(matches!(
            state.click((119.0, 110.0), 0, 2),
            Action::Button(37)
        ));
        let r = state.button_rect(1);
        assert!(matches!(
            state.click((r[0] + 1.0, r[1] + 1.0), 0, 2),
            Action::Button(101)
        ));
    }

    #[test]
    fn candidate_paging_selects_actual_inscription_index_and_forge_identity() {
        let mut state = State::open("irons_spellbooks:inscription_table_menu", &[])
            .unwrap()
            .unwrap();
        state.set_candidates(
            (0..15)
                .map(|i| (i, format!("Spell slot {i}"), None))
                .collect(),
        );
        let next = state.button_rect(2);
        state.click((next[0] + 1.0, next[1] + 1.0), 0, 3);
        assert!(matches!(
            state.click((184.0, 20.0), 0, 3),
            Action::Button(6)
        ));
        let apply = state.button_rect(0);
        assert!(matches!(
            state.click((apply[0] + 1.0, apply[1] + 1.0), 0, 3),
            Action::Button(-1)
        ));
        let mut forge = State::open(
            "irons_spellbooks:scroll_forge_menu",
            &extra_for(Variant::IronsScrollForge),
        )
        .unwrap()
        .unwrap();
        forge.set_candidates(vec![(7, "irons_spellbooks:firebolt".into(), None)]);
        let Action::Send(channel, bytes) = forge.click((184.0, 20.0), 0, 3) else {
            panic!("expected selected spell packet");
        };
        assert_eq!(channel, "irons_spellbooks:scroll_forge_select_spell");
        let mut r = Reader::new(&bytes);
        assert_eq!(
            [r.i32().unwrap(), r.i32().unwrap(), r.i32().unwrap()],
            [1, 64, 1]
        );
        assert_eq!(r.string(32767).unwrap(), "irons_spellbooks:firebolt");
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn pipez_edits_preserve_uuid_and_encode_tag_metadata_and_target() {
        let mut state = State::open("pipez:filter", &extra_for(Variant::PipezFilter))
            .unwrap()
            .unwrap();
        state.edit_text = [
            "#minecraft:logs".into(),
            "{Damage:2,Flag:1b}".into(),
            "1,64,-2,5".into(),
        ];
        state.pipe_filter.as_mut().unwrap().exact = true;
        let Action::Send(channel, bytes) = state.pipez_submit() else {
            panic!("expected filter update");
        };
        assert_eq!(channel, "pipez:update_filter");
        let mut r = Reader::new(&bytes);
        let tag = r.nbt().unwrap();
        assert_eq!(tag.get("ID"), Some(&Tag::IntArray(vec![0, 0, 0, 1])));
        assert_eq!(
            tag.get("Tag").unwrap().get("type"),
            Some(&Tag::String("TAG".into()))
        );
        assert_eq!(
            tag.get("Metadata").unwrap().get("Flag"),
            Some(&Tag::Byte(1))
        );
        assert_eq!(
            tag.get("Destination").unwrap().get("position"),
            Some(&Tag::IntArray(vec![1, 64, -2]))
        );
        assert_eq!(r.i32().unwrap(), 1);
        assert_eq!(r.remaining(), 0);
        let mut bad = extra_for(Variant::PipezFilter);
        bad.push(0);
        assert!(State::open("pipez:filter", &bad).unwrap().is_err());
    }

    #[test]
    fn apothic_stats_clues_are_atomic_and_reject_foreign_menu_payloads() {
        let mut state = State::open(
            "apothic_enchanting:enchanting_table",
            &extra_for(Variant::ApothEnchanting),
        )
        .unwrap()
        .unwrap();
        let mut w = Writer::new();
        w.f32(30.0);
        w.f32(20.0);
        w.f32(10.0);
        w.i32(2);
        w.varint(1);
        w.varint(4);
        w.bool(true);
        w.bool(false);
        state.payload(APOTHIC_STATS_CHANNEL, &w.data, 5).unwrap();
        assert_eq!(
            state.enchanting_stats.as_ref().unwrap()["blacklist"],
            json!([3])
        );
        let before = state.enchanting_stats.clone();
        let mut bad = w.data.clone();
        bad.push(1);
        assert!(state.payload(APOTHIC_STATS_CHANNEL, &bad, 5).is_err());
        assert_eq!(state.enchanting_stats, before);
        let mut clue = Writer::new();
        clue.i32(2);
        clue.varint(1);
        clue.varint(6);
        clue.varint(3);
        clue.bool(true);
        state.payload(APOTHIC_CLUE_CHANNEL, &clue.data, 5).unwrap();
        assert_eq!(state.clues[2], vec![(5, 3)]);
        let mut unrelated =
            State::open("supplementaries:present", &extra_for(Variant::SuppPresent))
                .unwrap()
                .unwrap();
        assert!(
            !unrelated
                .payload(APOTHIC_STATS_CHANNEL, &w.data, 5)
                .unwrap()
        );
    }

    #[test]
    fn aster_core_confirmation_and_phantom_packets_follow_exact_codecs() {
        let mut state = State::open("solsrelicsystem:aster_table", &[])
            .unwrap()
            .unwrap();
        let mut w = Writer::new();
        w.nbt(&Tag::String("Relic".into()));
        for i in [0xffffff, 1, 2, 20] {
            w.i32(i);
        }
        w.string("Attack");
        w.string("+");
        w.f64(2.0);
        w.f64(3.0);
        for i in [4, 10, 1] {
            w.i32(i);
        }
        w.bool(true);
        w.varint(0);
        state
            .payload(SOLS_CORE_PREVIEW_CHANNEL, &w.data, 2)
            .unwrap();
        assert!(state.details.iter().any(|line| line.contains("Cores 4")));
        let Action::Send(channel, bytes) = state.sols_response("confirm") else {
            panic!("expected aster confirmation");
        };
        assert_eq!(channel, "solsrelicsystem:aster_core_confirm_response");
        assert_eq!(bytes, [1]);
        let Action::Send(channel, bytes) = state.phantom_click((92.0, 162.0), 1, &[0]) else {
            panic!("expected offhand toggle");
        };
        assert_eq!(channel, "solsrelicsystem:phantom_slot_toggle");
        assert_eq!(bytes, [1]);
        state.phantom_locked = true;
        assert!(matches!(
            state.phantom_click((72.0, 162.0), 0, &[0]),
            Action::Consumed
        ));
    }

    #[test]
    fn industrial_controls_follow_actual_upgrade_factory_instead_of_generic_zero() {
        let mut state = State::open(
            "industrialforegoing:conveyor",
            &extra_for(Variant::IfConveyor),
        )
        .unwrap()
        .unwrap();
        assert!(state.buttons().is_empty());
        let tag = Tag::compound([(
            "Upgrades",
            Tag::compound([(
                "up",
                Tag::compound([
                    (
                        "factory",
                        Tag::String("industrialforegoing:conveyor_blinking_upgrade".into()),
                    ),
                    (
                        "customNBT",
                        Tag::compound([("HorizontalDisplacement", Tag::Int(3))]),
                    ),
                ]),
            )]),
        )]);
        state.set_machine_tag(&tag);
        assert_eq!(state.machine_kind, "blinking");
        let r = state.button_rect(1);
        let Action::Send(channel, bytes) = state.click((r[0] + 1.0, r[1] + 1.0), 0, 5) else {
            panic!("expected horizontal increase");
        };
        assert_eq!(channel, IF_CONVEYOR_BTN_CHANNEL);
        let mut r = Reader::new(&bytes);
        assert_eq!(r.i64().unwrap(), pack_block_pos([4, 67, 4]));
        assert_eq!(r.i32().unwrap(), 11);
        assert_eq!(r.i32().unwrap(), 1);
        r.nbt().unwrap();
        assert_eq!(r.remaining(), 0);
    }

    pub(super) fn extra_for(v: Variant) -> Vec<u8> {
        let mut w = Writer::new();
        match v {
            Variant::ApothSalvage
            | Variant::ApothAugmenting
            | Variant::ApothGemCase
            | Variant::ApothEnchanting
            | Variant::ApothLibrary
            | Variant::IronsScrollForge => w.i64(pack_block_pos([1, 64, 1])),
            Variant::ApothRavenEnchanting => {
                w.i64(pack_block_pos([1, 64, 1]));
                w.i32(1);
                w.i32(2);
                w.i32(3);
            }
            Variant::L2Filtered
            | Variant::L2Recycle
            | Variant::L2Upgrade
            | Variant::L2Dissolve
            | Variant::L2Augment
            | Variant::L2Shape => w.i32(0),
            Variant::SuppPresent
            | Variant::SuppTrappedPresent
            | Variant::SuppNoticeBoard
            | Variant::SuppCannon => {
                w.bool(true);
                w.i64(pack_block_pos([2, 65, 2]));
            }
            Variant::PipezExtract | Variant::PipezFilter => {
                w.i64(pack_block_pos([3, 66, 3]));
                w.varint(0);
                w.i32(1);
                if v == Variant::PipezFilter {
                    w.uuid(1);
                    w.bool(false);
                    w.bool(false);
                    w.bool(false);
                    w.bool(false);
                    w.bool(false);
                }
            }
            Variant::IfConveyor | Variant::IfTransporter => {
                w.i64(pack_block_pos([4, 67, 4]));
                w.varint(1);
            }
            _ => {}
        }
        w.data
    }

    #[test]
    fn red_merchant_uses_the_current_windows_offers_and_selects_the_clicked_row() {
        let mut state = State::open("supplementaries:red_merchant", &[])
            .unwrap()
            .unwrap();
        let mut w = Writer::new();
        w.varint(4);
        w.varint(8);
        for index in 0..8 {
            w.varint(20);
            w.varint(2);
            w.varint(0); // Exact cost components.
            w.varint(1);
            w.varint(10 + index);
            w.varint(0); // Result stack additions.
            w.varint(0); // Result stack removals.
            w.bool(false); // No second cost.
            w.bool(index == 0); // First offer is out of stock.
            for field in [0, 12, 2, 0] {
                w.i32(field);
            }
            w.f32(0.05);
            w.i32(0);
        }
        w.varint(2);
        w.varint(10);
        w.bool(true);
        w.bool(false);
        assert!(!state.payload(SUPP_SYNC_TRADES_CHANNEL, &w.data, 7).unwrap());
        assert_eq!(state.visible_trade_items().count(), 0);
        assert!(state.payload(SUPP_SYNC_TRADES_CHANNEL, &w.data, 4).unwrap());
        assert_eq!(state.visible_trade_items().count(), 14);
        assert!(matches!(state.click((10.0, 18.0), 0, 4), Action::Consumed));
        assert!(matches!(state.click((54.0, 146.0), 0, 4), Action::Consumed));
        let Action::Send(channel, payload) = state.click((10.0, 18.0), 0, 4) else {
            panic!("expected the second red merchant offer");
        };
        assert_eq!(channel, SUPP_SELECT_TRADE_CHANNEL);
        assert_eq!(payload, [1]);
    }

    #[test]
    fn opens_all_twenty_nine_magic_tech_menus_and_handles_channels() {
        assert_eq!(IDS.len(), 29);
        for &id in &IDS {
            let v = Variant::from_id(id).unwrap();
            let mut st = State::open(id, &extra_for(v)).unwrap().unwrap();
            for wire in 0..st.wire_slot_count() {
                if let Some(internal) = st.incoming_slot(wire) {
                    assert!(st.slot_position(internal).is_some());
                }
            }
            st.set_data(0, 5);
            let _ = st.nodes((0.0, 0.0));
            let _ = st.status();
        }

        // Industrial Foregoing hotbar-first player layout
        let conv = State::open(
            "industrialforegoing:conveyor",
            &extra_for(Variant::IfConveyor),
        )
        .unwrap()
        .unwrap();
        assert_eq!(conv.incoming_slot(0), Some(0)); // hotbar[0]
        assert_eq!(conv.incoming_slot(9), Some(9)); // main[0]

        // Sol's Relic S->C + C->S
        let mut sols = State::open("solsrelicsystem:aster_table", &[])
            .unwrap()
            .unwrap();
        let mut sp = Writer::new();
        sp.varint(0);
        sp.varint(0);
        sp.bool(false);
        sp.bool(true);
        sp.bool(true);
        sp.varint(10);
        assert!(
            sols.payload(SOLS_PHANTOM_SYNC_CHANNEL, &sp.data, 1)
                .unwrap()
        );

        let mut sp2 = Writer::new();
        sp2.nbt(&Tag::String("Tier 2".into()));
        sp2.i32(0xffffff);
        sp2.bool(false);
        sp2.i32(2);
        sp2.i32(20);
        sp2.varint(0);
        assert!(sols.payload(SOLS_MILESTONE_CHANNEL, &sp2.data, 1).unwrap());
        assert_eq!(sols.preview_label.as_deref(), Some("Tier 2"));
        assert_eq!(sols.slot_position(300), Some((243.0, 67.0)));
        assert_eq!(sols.slot_position(9), Some((154.0, 184.0)));
        let mut result = Writer::new();
        result.bool(false);
        result.nbt(&Tag::String("Relic".into()));
        result.i32(0xffffff);
        result.string("Attack");
        result.string("+");
        result.f64(5.0);
        result.i32(2);
        result.i32(20);
        result.i32(4);
        result.bool(false);
        result.string("No dust");
        result.varint(0);
        result.varint(0);
        assert!(
            sols.payload(SOLS_REROLL_RESULT_CHANNEL, &result.data, 1)
                .unwrap()
        );
        assert_eq!(
            sols.preview_label.as_deref(),
            Some("Could not update Relic")
        );

        // Twilight Forest uncrafting sync + switch
        let mut tf = State::open("twilightforest:uncrafting", &[])
            .unwrap()
            .unwrap();
        let mut tw = Writer::new();
        tw.f64(1.0);
        tw.f64(1.0);
        tw.bool(false);
        tw.bool(false);
        tw.bool(false);
        tw.bool(false);
        tw.varint(0);
        tw.bool(false);
        tw.varint(0);
        tw.bool(false);
        assert!(tf.payload(TF_SYNC_UNCRAFTING_CHANNEL, &tw.data, 1).unwrap());
        let r = tf.button_rect(1);
        let Action::Send(ch, _) = tf.click((r[0] + 2.0, r[1] + 2.0), 0, 1) else {
            panic!("expected tf switch");
        };
        assert_eq!(ch, TF_SWITCH_UNCRAFTING_CHANNEL);

        assert!(State::open("l2artifacts:upgrade", &[1]).unwrap().is_err());
    }

    const PLACEBO_START: &str = "placebo:reload_sync_start";
    const PLACEBO_CONTENT: &str = "placebo:reload_sync_content";
    const PLACEBO_END: &str = "placebo:reload_sync_end";
    const DATA_MAP_SYNC: &str = "neoforge:registry_data_map_sync";

    fn placebo_path(path: &str) -> Vec<u8> {
        let mut w = Writer::new();
        w.string(path);
        w.data
    }

    fn placebo_content(path: &str, key: &str, subtype: &str, value: i32) -> Vec<u8> {
        let mut w = Writer::new();
        w.string(path);
        w.string(key);
        w.string(subtype);
        w.nbt(&Tag::compound([("value", Tag::Int(value))]));
        w.data
    }

    fn data_map_sync(registry: &str, map: &str, entries: &[(&str, &str)]) -> Vec<u8> {
        let mut w = Writer::new();
        w.string(registry);
        w.varint(1);
        w.string(map);
        w.varint(entries.len() as i32);
        for (item, json) in entries {
            w.string(item);
            w.string(json);
        }
        w.data
    }

    fn live_keys(globals: &RegistryGlobals, path: &str) -> Vec<String> {
        globals
            .live
            .get(path)
            .map(|entries| entries.keys().cloned().collect())
            .unwrap_or_default()
    }

    #[test]
    fn placebo_reload_data_is_visible_only_after_the_end_packet() {
        let mut globals = RegistryGlobals::default();
        assert!(
            globals
                .payload(PLACEBO_START, &placebo_path("affixes"))
                .unwrap()
        );
        assert!(
            globals
                .payload(
                    PLACEBO_CONTENT,
                    &placebo_content("affixes", "apotheosis:crit", "apotheosis:attribute", 1)
                )
                .unwrap()
        );
        assert!(globals.live.is_empty());
        assert_eq!(globals.revision(), 0);
        assert!(
            globals
                .payload(PLACEBO_END, &placebo_path("affixes"))
                .unwrap()
        );
        assert_eq!(live_keys(&globals, "affixes"), ["apotheosis:crit"]);
        assert_eq!(globals.revision(), 1);
        assert!(globals.staging.is_empty());
    }

    #[test]
    fn placebo_second_reload_replaces_the_previous_registry_only_when_it_ends() {
        let mut globals = RegistryGlobals::default();
        for (key, value) in [("apotheosis:old", 1)] {
            globals
                .payload(PLACEBO_START, &placebo_path("gems"))
                .unwrap();
            globals
                .payload(
                    PLACEBO_CONTENT,
                    &placebo_content("gems", key, "apotheosis:gem", value),
                )
                .unwrap();
            globals
                .payload(PLACEBO_END, &placebo_path("gems"))
                .unwrap();
        }
        globals
            .payload(PLACEBO_START, &placebo_path("gems"))
            .unwrap();
        globals
            .payload(
                PLACEBO_CONTENT,
                &placebo_content("gems", "apotheosis:new", "apotheosis:gem", 2),
            )
            .unwrap();
        assert_eq!(live_keys(&globals, "gems"), ["apotheosis:old"]);
        globals
            .payload(PLACEBO_END, &placebo_path("gems"))
            .unwrap();
        assert_eq!(live_keys(&globals, "gems"), ["apotheosis:new"]);
        assert_eq!(globals.revision(), 2);
    }

    #[test]
    fn placebo_new_start_discards_an_unfinished_staging_registry() {
        let mut globals = RegistryGlobals::default();
        globals
            .payload(PLACEBO_START, &placebo_path("rarities"))
            .unwrap();
        globals
            .payload(
                PLACEBO_CONTENT,
                &placebo_content("rarities", "apotheosis:stale", "apotheosis:rarity", 1),
            )
            .unwrap();
        globals
            .payload(PLACEBO_START, &placebo_path("rarities"))
            .unwrap();
        globals
            .payload(
                PLACEBO_CONTENT,
                &placebo_content("rarities", "apotheosis:fresh", "apotheosis:rarity", 2),
            )
            .unwrap();
        globals
            .payload(PLACEBO_END, &placebo_path("rarities"))
            .unwrap();
        assert_eq!(live_keys(&globals, "rarities"), ["apotheosis:fresh"]);
    }

    #[test]
    fn placebo_content_or_end_outside_a_reload_is_rejected_without_changing_state() {
        let mut globals = RegistryGlobals::default();
        assert!(
            globals
                .payload(
                    PLACEBO_CONTENT,
                    &placebo_content("affixes", "apotheosis:a", "apotheosis:b", 1)
                )
                .is_err()
        );
        assert!(
            globals
                .payload(PLACEBO_END, &placebo_path("affixes"))
                .is_err()
        );
        assert!(globals.live.is_empty());
        assert_eq!(globals.revision(), 0);
    }

    #[test]
    fn placebo_rejects_invalid_keys_trailing_bytes_and_oversized_payloads() {
        let mut globals = RegistryGlobals::default();
        globals
            .payload(PLACEBO_START, &placebo_path("affixes"))
            .unwrap();
        assert!(
            globals
                .payload(
                    PLACEBO_CONTENT,
                    &placebo_content("affixes", "Bad Key", "apotheosis:b", 1)
                )
                .is_err()
        );
        assert!(
            globals
                .payload(
                    PLACEBO_CONTENT,
                    &placebo_content("affixes", "apotheosis:a", "no_namespace", 1)
                )
                .is_err()
        );
        let mut trailing = placebo_path("affixes");
        trailing.push(0);
        assert!(globals.payload(PLACEBO_START, &trailing).is_err());
        assert!(
            globals
                .payload(PLACEBO_START, &vec![0; 262_145])
                .is_err()
        );
        assert!(
            globals
                .payload(PLACEBO_CONTENT, &placebo_path(&"x".repeat(51)))
                .is_err()
        );
    }

    #[test]
    fn placebo_staging_rejects_more_than_4096_entries_per_registry() {
        let mut globals = RegistryGlobals::default();
        globals
            .payload(PLACEBO_START, &placebo_path("gems"))
            .unwrap();
        for index in 0..4096 {
            let key = format!("apotheosis:gem_{index}");
            assert!(
                globals
                    .payload(
                        PLACEBO_CONTENT,
                        &placebo_content("gems", &key, "apotheosis:gem", index)
                    )
                    .unwrap()
            );
        }
        assert!(
            globals
                .payload(
                    PLACEBO_CONTENT,
                    &placebo_content("gems", "apotheosis:one_too_many", "apotheosis:gem", 0)
                )
                .is_err()
        );
    }

    #[test]
    fn placebo_unknown_registry_path_or_channel_is_not_handled() {
        let mut globals = RegistryGlobals::default();
        assert!(
            !globals
                .payload(PLACEBO_START, &placebo_path("unknown_registry"))
                .unwrap()
        );
        assert!(
            !globals
                .payload(
                    PLACEBO_CONTENT,
                    &placebo_content("unknown_registry", "a:b", "c:d", 1)
                )
                .unwrap()
        );
        assert!(
            !globals
                .payload("placebo:reload_sync_other", &placebo_path("affixes"))
                .unwrap()
        );
        assert!(
            !globals
                .payload("minecraft:brand", &placebo_path("affixes"))
                .unwrap()
        );
        assert!(globals.staging.is_empty());
        assert_eq!(globals.revision(), 0);
    }

    #[test]
    fn registry_data_map_sync_applies_loot_category_overrides_and_bumps_the_revision() {
        let mut globals = RegistryGlobals::default();
        let bytes = data_map_sync(
            "minecraft:item",
            "apotheosis:loot_category_overrides",
            &[("minecraft:stick", "\"apotheosis:tool\"")],
        );
        assert!(globals.payload(DATA_MAP_SYNC, &bytes).unwrap());
        assert_eq!(
            globals.item_category("minecraft:stick"),
            Some("apotheosis:tool")
        );
        assert_eq!(globals.item_category("minecraft:dirt"), None);
        assert_eq!(globals.revision(), 1);
    }

    #[test]
    fn registry_data_map_sync_for_other_maps_is_handled_without_changing_overrides() {
        let mut globals = RegistryGlobals::default();
        let bytes = data_map_sync(
            "minecraft:item",
            "neoforge:furnace_fuels",
            &[("minecraft:coal", "{\"burn_time\":1600}")],
        );
        assert!(globals.payload(DATA_MAP_SYNC, &bytes).unwrap());
        assert_eq!(globals.item_category("minecraft:coal"), None);
        assert_eq!(globals.revision(), 0);
    }

    #[test]
    fn registry_data_map_sync_rejects_bad_json_keys_trailing_bytes_and_oversize() {
        let mut globals = RegistryGlobals::default();
        let map = "apotheosis:loot_category_overrides";
        let bad_json = data_map_sync("minecraft:item", map, &[("minecraft:stick", "{not json")]);
        assert!(globals.payload(DATA_MAP_SYNC, &bad_json).is_err());
        let bad_item = data_map_sync("minecraft:item", map, &[("Stick", "\"apotheosis:tool\"")]);
        assert!(globals.payload(DATA_MAP_SYNC, &bad_item).is_err());
        let bad_category = data_map_sync("minecraft:item", map, &[("minecraft:stick", "\"Tool\"")]);
        assert!(globals.payload(DATA_MAP_SYNC, &bad_category).is_err());
        let mut trailing = data_map_sync("minecraft:item", map, &[]);
        trailing.push(0);
        assert!(globals.payload(DATA_MAP_SYNC, &trailing).is_err());
        assert!(
            globals
                .payload(DATA_MAP_SYNC, &vec![0; 8 * 1024 * 1024 + 1])
                .is_err()
        );
        assert_eq!(globals.item_category("minecraft:stick"), None);
        assert_eq!(globals.revision(), 0);
    }

    fn moonlight_entity_target(entity: i32) -> Vec<u8> {
        let mut w = Writer::new();
        w.bool(false);
        w.varint(entity);
        w.data
    }

    #[test]
    fn supplementaries_present_maps_its_delegating_slot_before_the_player_rows() {
        // PresentContainerMenu: DelegatingSlot at getSlotX/getSlotY = (17, 20), then three
        // rows at (8 + c * 18, 84 + r * 18) and the hotbar at y 142.
        let extra = extra_for(Variant::SuppPresent);
        let state = State::open("supplementaries:present", &extra)
            .unwrap()
            .unwrap();
        assert_eq!(state.wire_slot_count(), 37);
        assert_eq!(state.incoming_slot(0), Some(300));
        assert_eq!(state.slot_position(300), Some((17.0, 20.0)));
        assert_eq!(state.incoming_slot(1), Some(9));
        assert_eq!(state.slot_position(9), Some((8.0, 84.0)));
        assert_eq!(state.incoming_slot(27), Some(35));
        assert_eq!(state.slot_position(35), Some((152.0, 120.0)));
        assert_eq!(state.incoming_slot(28), Some(0));
        assert_eq!(state.slot_position(0), Some((8.0, 142.0)));
        assert_eq!(state.incoming_slot(37), None);
        // The FriendlyByteBuf constructor reads one TileOrEntityTarget and nothing else.
        assert_eq!(state.pos_raw, Some(pack_block_pos([2, 65, 2])));
        let entity = State::open("supplementaries:present", &moonlight_entity_target(77))
            .unwrap()
            .unwrap();
        assert_eq!(entity.target_entity, Some(77));
        assert_eq!(entity.pos_raw, None);
        let mut trailing = extra.clone();
        trailing.push(0);
        assert!(
            State::open("supplementaries:present", &trailing)
                .unwrap()
                .is_err()
        );
    }

    #[test]
    fn supplementaries_trapped_present_pack_button_sends_tile_pos_and_packed_flag() {
        // TrappedPresentContainerMenu: slot at (62, 36), then the standard player rows.
        let mut state = State::open(
            "supplementaries:trapped_present",
            &extra_for(Variant::SuppTrappedPresent),
        )
        .unwrap()
        .unwrap();
        assert_eq!(state.incoming_slot(0), Some(300));
        assert_eq!(state.slot_position(300), Some((62.0, 36.0)));
        assert_eq!(state.incoming_slot(1), Some(9));
        assert_eq!(state.slot_position(9), Some((8.0, 84.0)));
        assert_eq!(state.incoming_slot(36), Some(8));
        assert_eq!(state.slot_position(8), Some((152.0, 142.0)));
        assert_eq!(state.incoming_slot(37), None);
        // TrappedPresentScreen: the 22x22 PackButton sits at (93, 33); packing sends
        // ServerBoundSetTrappedPresentPacket(tile.getBlockPos(), true), written as
        // writeBlockPos then writeBoolean.
        assert_eq!(state.button_rect(0), [93.0, 33.0, 22.0, 22.0]);
        let Action::Send(channel, bytes) = state.click((94.0, 34.0), 0, 1) else {
            panic!("expected the trapped present pack packet");
        };
        assert_eq!(channel, SUPP_SET_TRAPPED_CHANNEL);
        let mut r = Reader::new(&bytes);
        assert_eq!(r.i64().unwrap(), pack_block_pos([2, 65, 2]));
        assert!(r.bool().unwrap());
        assert_eq!(r.remaining(), 0);
        // The packet needs a block position; an entity target has none to send.
        let mut entity = State::open(
            "supplementaries:trapped_present",
            &moonlight_entity_target(5),
        )
        .unwrap()
        .unwrap();
        assert!(matches!(entity.click((94.0, 34.0), 0, 1), Action::Ignored));
    }

    fn item_transporter_tag() -> Tag {
        Tag::compound([(
            "Transporters",
            Tag::compound([(
                "up",
                Tag::compound([(
                    "factory",
                    Tag::String("industrialforegoing:item_transporter_type".into()),
                )]),
            )]),
        )])
    }

    // l2artifacts FilteredMenu ("filtered" menu_layout) and AbstractScrollerMenu: input
    // (143, 35), output (143, 89), a 6x6 grid from (26, 17); current_count is the IntDataSlot
    // at 2-3, max_row is 6 and row is 7. clickMenuButton(cell + 2) needs
    // cell + row * 6 < current_count, and the up/down ids 100/101 move the row.
    #[test]
    fn l2_filtered_grid_uses_layout_coords_and_scroller_counts() {
        let mut state = State::open("l2artifacts:filtered", &extra_for(Variant::L2Filtered))
            .unwrap()
            .unwrap();
        assert_eq!(state.slot_position(300), Some((143.0, 35.0)));
        assert_eq!(state.slot_position(301), Some((143.0, 89.0)));
        assert_eq!(state.slot_position(302), Some((26.0, 17.0)));
        assert_eq!(state.slot_position(337), Some((116.0, 107.0)));
        assert_eq!(state.slot_position(9), Some((8.0, 138.0)));
        assert_eq!(state.slot_position(0), Some((8.0, 196.0)));
        assert_eq!(state.incoming_slot(0), Some(9));
        assert_eq!(state.incoming_slot(27), Some(0));
        assert_eq!(state.incoming_slot(36), Some(300));
        state.set_data(2, 0);
        state.set_data(3, 8);
        assert!(matches!(state.click((45.0, 36.0), 0, 3), Action::Button(9)));
        assert!(matches!(state.click((63.0, 36.0), 0, 3), Action::Consumed));
        // The high DataSlot carries bits 16..31: 0x0001_0000 items unlock cell 8.
        state.set_data(2, 1);
        state.set_data(3, 0);
        assert!(matches!(
            state.click((63.0, 36.0), 0, 3),
            Action::Button(10)
        ));
        state.set_data(2, 0);
        state.set_data(3, 8);
        state.set_data(6, 7);
        let up = state.button_rect(0);
        let down = state.button_rect(1);
        let up_enabled = |state: &State| {
            state
                .nodes((0.0, 0.0))
                .iter()
                .find(|node| node.id == "l2artifacts:filtered-up")
                .unwrap()
                .enabled
        };
        assert!(!up_enabled(&state));
        assert!(matches!(
            state.click((up[0] + 1.0, up[1] + 1.0), 0, 3),
            Action::Consumed
        ));
        assert!(matches!(
            state.click((down[0] + 1.0, down[1] + 1.0), 0, 3),
            Action::Button(101)
        ));
        assert!(up_enabled(&state));
        // Row 1: cell 0 is item 6 and cell 2 is item 8, past current_count.
        assert!(matches!(state.click((27.0, 18.0), 0, 3), Action::Button(2)));
        assert!(matches!(state.click((63.0, 18.0), 0, 3), Action::Consumed));
        assert!(matches!(
            state.click((down[0] + 1.0, down[1] + 1.0), 0, 3),
            Action::Consumed
        ));
        assert!(matches!(
            state.click((up[0] + 1.0, up[1] + 1.0), 0, 3),
            Action::Button(100)
        ));
    }

    // l2artifacts RecycleMenu ("recycle" menu_layout): one input at (143, 35), then the grid.
    // RecycleMenuScreen.click toggles sel bit id - 2 (BoolArrayDataSlot from data slot 12)
    // before AbstractScrollerScreen.click checks current_count; the output comp sends 50.
    // RecycleMenu.fromNetwork reads one int.
    #[test]
    fn l2_recycle_toggles_selection_bits_and_rejects_bad_extra() {
        let mut state = State::open("l2artifacts:recycle", &extra_for(Variant::L2Recycle))
            .unwrap()
            .unwrap();
        assert_eq!(state.slot_position(300), Some((143.0, 35.0)));
        assert_eq!(state.slot_position(301), Some((26.0, 17.0)));
        assert_eq!(state.slot_position(336), Some((116.0, 107.0)));
        assert_eq!(state.slot_position(337), None);
        state.set_data(2, 0);
        state.set_data(3, 20);
        // Cell 17 is the sixth column of the third row: sel word 13, bit 1.
        assert!(matches!(
            state.click((117.0, 54.0), 0, 4),
            Action::Button(19)
        ));
        assert_eq!(state.data[13], 1 << 1);
        assert!(matches!(
            state.click((117.0, 54.0), 0, 4),
            Action::Button(19)
        ));
        assert_eq!(state.data[13], 0);
        // Cell 35 is past current_count: the bit still flips, but no button id is sent.
        assert!(matches!(
            state.click((117.0, 108.0), 0, 4),
            Action::Consumed
        ));
        assert_eq!(state.data[14], 1 << 3);
        assert_eq!(state.button_rect(0), [142.0, 88.0, 18.0, 18.0]);
        assert!(matches!(
            state.click((150.0, 96.0), 0, 4),
            Action::Button(50)
        ));
        let all = state.button_rect(1);
        assert!(matches!(
            state.click((all[0] + 1.0, all[1] + 1.0), 0, 4),
            Action::Button(51)
        ));
        assert!(
            State::open("l2artifacts:recycle", &[0; 3])
                .unwrap()
                .is_err()
        );
        assert!(
            State::open("l2artifacts:recycle", &[0; 5])
                .unwrap()
                .is_err()
        );
    }

    // l2artifacts ShapeMenu, "shape" menu_layout: OUTPUT (98, 89), ARTIFACT_MAIN (98, 35),
    // BOOST_MAIN (134, 35), then ARTIFACT_SUB y 35, STAT_SUB y 17 and BOOST_SUB y 53, four
    // slots each from x 8.
    #[test]
    fn l2_shape_slots_follow_shape_menu_layout() {
        let state = State::open("l2artifacts:shape", &extra_for(Variant::L2Shape))
            .unwrap()
            .unwrap();
        let expected = [
            (98.0, 89.0),
            (98.0, 35.0),
            (134.0, 35.0),
            (8.0, 35.0),
            (26.0, 35.0),
            (44.0, 35.0),
            (62.0, 35.0),
            (8.0, 17.0),
            (26.0, 17.0),
            (44.0, 17.0),
            (62.0, 17.0),
            (8.0, 53.0),
            (26.0, 53.0),
            (44.0, 53.0),
            (62.0, 53.0),
        ];
        for (own, position) in expected.into_iter().enumerate() {
            assert_eq!(state.slot_position(own_slot_id(own)), Some(position));
        }
        assert_eq!(state.slot_position(own_slot_id(15)), None);
        assert_eq!(state.incoming_slot(36), Some(own_slot_id(0)));
        assert_eq!(state.incoming_slot(50), Some(own_slot_id(14)));
        assert!(state.buttons().is_empty());
    }

    // l2artifacts UpgradeMenu: imageHeight 220, "input" at (80, 21); IntDataSlots experience
    // (0-1) and exp_cost (2-3). clickMenuButton(0) accepts only 0 < exp_cost <= experience,
    // and the low DataSlot is masked to 16 bits.
    #[test]
    fn l2_upgrade_apply_requires_cost_within_experience() {
        let mut state = State::open("l2artifacts:upgrade", &extra_for(Variant::L2Upgrade))
            .unwrap()
            .unwrap();
        assert_eq!(state.variant.size(), (176.0, 220.0));
        assert_eq!(state.slot_position(9), Some((8.0, 138.0)));
        assert_eq!(state.slot_position(0), Some((8.0, 196.0)));
        assert_eq!(state.slot_position(300), Some((80.0, 21.0)));
        assert_eq!(state.slot_position(301), None);
        let rect = state.button_rect(0);
        let point = (rect[0] + 1.0, rect[1] + 1.0);
        assert!(matches!(state.click(point, 0, 6), Action::Consumed));
        // experience 0x0001_0000 against exp_cost 0x0001_0001.
        state.set_data(0, 1);
        state.set_data(1, 0);
        state.set_data(2, 1);
        state.set_data(3, 1);
        assert!(matches!(state.click(point, 0, 6), Action::Consumed));
        state.set_data(1, 1);
        assert!(matches!(state.click(point, 0, 6), Action::Button(0)));
        // A short -1 in the low half is 0xffff, so exp_cost becomes 0x0001_ffff.
        state.set_data(3, -1);
        assert!(matches!(state.click(point, 0, 6), Action::Consumed));
    }

    // l2artifacts AugmentMenu: "input" at (80, 21) and in_0..in_2 at x 8, 26 and 44 on y 21;
    // button 0 follows UpgradeMenu's exp_cost rule.
    #[test]
    fn l2_augment_slots_and_apply_gate_match_augment_menu() {
        let mut state = State::open("l2artifacts:augment", &extra_for(Variant::L2Augment))
            .unwrap()
            .unwrap();
        let expected = [(80.0, 21.0), (8.0, 21.0), (26.0, 21.0), (44.0, 21.0)];
        for (own, position) in expected.into_iter().enumerate() {
            assert_eq!(state.slot_position(own_slot_id(own)), Some(position));
        }
        assert_eq!(state.incoming_slot(36), Some(own_slot_id(0)));
        assert_eq!(state.incoming_slot(39), Some(own_slot_id(3)));
        assert_eq!(state.incoming_slot(40), None);
        assert_eq!(state.button_rect(0), [115.0, 20.0, 18.0, 18.0]);
        state.set_data(1, 30);
        state.set_data(3, 30);
        assert!(matches!(
            state.click((116.0, 21.0), 0, 7),
            Action::Button(0)
        ));
        state.set_data(3, 31);
        assert!(matches!(state.click((116.0, 21.0), 0, 7), Action::Consumed));
        state.set_data(3, 0);
        assert!(matches!(state.click((116.0, 21.0), 0, 7), Action::Consumed));
    }

    // GemCaseScreen.tryUpgrade sends Placebo ButtonClickPayload(purity.ordinal(), | 0x1000
    // with shift), a single VarInt; GemCaseMenu ignores it without a selected gem. The purity
    // slots sit at (21 + ordinal * 18, 91).
    #[test]
    fn gem_case_upgrade_sends_placebo_varint_purity_with_shift_bit() {
        let mut state = State::open("apotheosis:gem_case", &extra_for(Variant::ApothGemCase))
            .unwrap()
            .unwrap();
        assert_eq!(state.slot_position(own_slot_id(2)), Some((21.0, 91.0)));
        assert_eq!(state.slot_position(own_slot_id(7)), Some((111.0, 91.0)));
        let chipped = state.button_rect(0);
        let perfect = state.button_rect(4);
        let chipped = (chipped[0] + 1.0, chipped[1] + 1.0);
        let perfect = (perfect[0] + 1.0, perfect[1] + 1.0);
        assert!(matches!(state.click(chipped, 0, 8), Action::Consumed));
        assert!(matches!(state.click(perfect, 1, 8), Action::Ignored));
        state.set_gem_catalogue(vec!["apotheosis:ruby".into()]);
        let Action::Send(channel, _) = state.click((184.0, 20.0), 0, 8) else {
            panic!("expected gem selection");
        };
        assert_eq!(channel, "apotheosis:gem_case_select");
        let Action::Send(channel, bytes) = state.click(chipped, 0, 8) else {
            panic!("expected chipped upgrade");
        };
        assert_eq!(channel, PLACEBO_BUTTON_CLICK_CHANNEL);
        assert_eq!(bytes, [0x01]);
        let Action::Send(channel, bytes) = state.click(perfect, 1, 8) else {
            panic!("expected shift upgrade");
        };
        assert_eq!(channel, PLACEBO_BUTTON_CLICK_CHANNEL);
        assert_eq!(bytes, [0x85, 0x20]);
        assert_eq!(Reader::new(&bytes).varint().unwrap(), 0x1005);
    }

    // GemCuttingMenu: base (62, 45), top (62, 12), left (33, 64), right (90, 64), then
    // addPlayerSlots(8, 98); GemCuttingScreen: imageHeight 180, SimpleTexButton 18x18 at
    // (135, 44).
    #[test]
    fn gem_cutting_slots_and_cut_button_match_screen_geometry() {
        let mut state = State::open("apotheosis:gem_cutting", &[]).unwrap().unwrap();
        let expected = [(62.0, 45.0), (62.0, 12.0), (33.0, 64.0), (90.0, 64.0)];
        for (own, position) in expected.into_iter().enumerate() {
            assert_eq!(state.slot_position(own_slot_id(own)), Some(position));
        }
        assert_eq!(state.incoming_slot(0), Some(own_slot_id(0)));
        assert_eq!(state.incoming_slot(4), Some(9));
        assert_eq!(state.incoming_slot(39), Some(8));
        assert_eq!(state.slot_position(9), Some((8.0, 98.0)));
        assert_eq!(state.slot_position(0), Some((8.0, 156.0)));
        assert!(matches!(
            state.click((136.0, 45.0), 0, 9),
            Action::Button(0)
        ));
        assert!(matches!(state.click((134.0, 45.0), 0, 9), Action::Ignored));
    }

    // SalvagingMenu: 12 inputs from (17, 17) four wide and 6 outputs from (124, 17) two wide,
    // 19 px apart, then addPlayerSlots(8, 92); SalvagingScreen: imageHeight 174, salvage
    // SimpleTexButton 18x18 at (98, 34). The menu extra data is one BlockPos.
    #[test]
    fn salvage_slots_and_button_match_salvaging_screen() {
        let mut state = State::open("apotheosis:salvage", &extra_for(Variant::ApothSalvage))
            .unwrap()
            .unwrap();
        assert_eq!(state.slot_position(own_slot_id(0)), Some((17.0, 17.0)));
        assert_eq!(state.slot_position(own_slot_id(11)), Some((74.0, 55.0)));
        assert_eq!(state.slot_position(own_slot_id(12)), Some((124.0, 17.0)));
        assert_eq!(state.slot_position(own_slot_id(17)), Some((143.0, 55.0)));
        assert_eq!(state.slot_position(9), Some((8.0, 92.0)));
        assert_eq!(state.slot_position(0), Some((8.0, 150.0)));
        assert_eq!(state.button_rect(0), [98.0, 34.0, 18.0, 18.0]);
        assert!(matches!(
            state.click((99.0, 35.0), 0, 10),
            Action::Button(0)
        ));
        assert!(matches!(state.click((97.0, 35.0), 0, 10), Action::Ignored));
        assert!(State::open("apotheosis:salvage", &[0; 9]).unwrap().is_err());
    }

    // RavenEnchantmentScreen.mouseClicked: isHovering(59, 72 | 82 | 92, 110, 11), widened one
    // pixel per side, picks eterna, quanta, then arcana; updateDraggedValue stores
    // round(clamp((x - 59) / 110, 0, 1) * 100) and SetRavenStatsPayload writes three INTs.
    // RavenEnchantmentMenu.fromBuf reads a BlockPos and three ints; ApothEnchantmentMenu puts
    // its slots at (15, 47) and (35, 47) under imageHeight 197.
    #[test]
    fn raven_sliders_send_rounded_stats_and_reject_bad_extra() {
        fn raven_sent_stats(action: Action) -> [i32; 3] {
            let Action::Send(channel, bytes) = action else {
                panic!("expected SetRavenStatsPayload");
            };
            assert_eq!(channel, RAVEN_STATS_CHANNEL);
            let mut r = Reader::new(&bytes);
            let stats = [r.i32().unwrap(), r.i32().unwrap(), r.i32().unwrap()];
            assert_eq!(r.remaining(), 0);
            stats
        }
        let id = "apothic_enchanting:raven_enchanting_table";
        let mut state = State::open(id, &extra_for(Variant::ApothRavenEnchanting))
            .unwrap()
            .unwrap();
        assert_eq!(state.raven_stats, [1, 2, 3]);
        assert_eq!(state.slot_position(own_slot_id(0)), Some((15.0, 47.0)));
        assert_eq!(state.slot_position(own_slot_id(1)), Some((35.0, 47.0)));
        assert_eq!(state.slot_position(9), Some((8.0, 115.0)));
        assert_eq!(state.slot_position(0), Some((8.0, 173.0)));
        assert_eq!(
            raven_sent_stats(state.click((114.0, 85.0), 0, 11)),
            [1, 50, 3]
        );
        assert!(matches!(
            state.click((114.0, 85.0), 0, 11),
            Action::Consumed
        ));
        // y 92 lies in both widened bars; quanta is checked first.
        assert_eq!(
            raven_sent_stats(state.click((60.0, 92.0), 0, 11)),
            [1, 1, 3]
        );
        assert_eq!(
            raven_sent_stats(state.click((168.5, 100.0), 0, 11)),
            [1, 1, 100]
        );
        assert_eq!(
            raven_sent_stats(state.click((58.0, 100.0), 0, 11)),
            [1, 1, 0]
        );
        let mut short = Writer::new();
        short.i64(pack_block_pos([1, 64, 1]));
        short.i32(1);
        short.i32(2);
        assert!(State::open(id, &short.data).unwrap().is_err());
        let mut long = extra_for(Variant::ApothRavenEnchanting);
        long.push(0);
        assert!(State::open(id, &long).unwrap().is_err());
    }

    // ContainerTransporter: hotbar first at y 142, main rows from (8, 84), then the augment
    // column at (180, 11). TransporterButtonInteractMessage and TransporterSyncMessage are
    // Titanium Messages whose int fields travel as VarInt; the open data's Direction is an
    // enum ordinal below 6.
    #[test]
    fn transporter_uses_titanium_varints_and_clear_slot_layout() {
        let id = "industrialforegoing:transporter";
        let mut state = State::open(id, &extra_for(Variant::IfTransporter))
            .unwrap()
            .unwrap();
        assert_eq!(state.sync_contents_count(40), Some(4));
        assert_eq!(state.incoming_slot(0), Some(0));
        assert_eq!(state.incoming_slot(9), Some(9));
        assert_eq!(state.incoming_slot(36), Some(own_slot_id(0)));
        assert_eq!(state.slot_position(0), Some((8.0, 142.0)));
        assert_eq!(state.slot_position(9), Some((8.0, 84.0)));
        assert_eq!(state.slot_position(own_slot_id(0)), Some((180.0, 11.0)));
        assert_eq!(state.slot_position(own_slot_id(3)), Some((180.0, 65.0)));
        state.set_machine_tag(&item_transporter_tag());
        assert_eq!(state.machine_kind, "item");
        let rect = state.button_rect(0);
        let Action::Send(channel, bytes) = state.click((rect[0] + 1.0, rect[1] + 1.0), 0, 13)
        else {
            panic!("expected transporter button");
        };
        assert_eq!(channel, IF_TRANSPORTER_BTN_CHANNEL);
        let mut r = Reader::new(&bytes);
        assert_eq!(r.i64().unwrap(), pack_block_pos([4, 67, 4]));
        let _button = r.varint().unwrap();
        assert_eq!(r.varint().unwrap(), 1);
        r.nbt().unwrap();
        assert_eq!(r.remaining(), 0);
        let sync_tag = Tag::compound([("Speed", Tag::Int(2))]);
        let mut sync = Writer::new();
        sync.i64(pack_block_pos([4, 67, 4]));
        sync.nbt(&sync_tag);
        sync.varint(1);
        sync.varint(0);
        assert!(
            state
                .payload(IF_TRANSPORTER_SYNC_CHANNEL, &sync.data, 13)
                .unwrap()
        );
        assert!(state.machine_sync.is_some());
        let mut other_side = Writer::new();
        other_side.i64(pack_block_pos([4, 67, 4]));
        other_side.nbt(&sync_tag);
        other_side.varint(2);
        other_side.varint(0);
        assert!(
            !state
                .payload(IF_TRANSPORTER_SYNC_CHANNEL, &other_side.data, 13)
                .unwrap()
        );
        let mut fixed = Writer::new();
        fixed.i64(pack_block_pos([4, 67, 4]));
        fixed.nbt(&sync_tag);
        fixed.i32(1);
        fixed.i32(0);
        assert!(
            state
                .payload(IF_TRANSPORTER_SYNC_CHANNEL, &fixed.data, 13)
                .is_err()
        );
        let mut bad_side = Writer::new();
        bad_side.i64(pack_block_pos([4, 67, 4]));
        bad_side.varint(6);
        assert!(State::open(id, &bad_side.data).unwrap().is_err());
    }

    // TransmogTableMenu: addPlayerInventory(19, 118), addPlayerHotbar(19, 176),
    // addPlayerArmor(6, 26), then the transmog slot at (33, 54).
    #[test]
    fn transmog_player_rows_and_paging_follow_transmog_table_menu() {
        let mut state = State::open("irons_lib:transmog_menu", &[])
            .unwrap()
            .unwrap();
        assert_eq!(state.slot_position(9), Some((19.0, 118.0)));
        assert_eq!(state.slot_position(35), Some((163.0, 154.0)));
        assert_eq!(state.slot_position(0), Some((19.0, 176.0)));
        assert_eq!(state.slot_position(503), Some((6.0, 26.0)));
        assert_eq!(state.incoming_slot(0), Some(9));
        assert_eq!(state.incoming_slot(27), Some(0));
        assert_eq!(state.incoming_slot(36), Some(503));
        assert_eq!(state.incoming_slot(40), Some(300));
        for idx in 0..4 {
            let rect = state.button_rect(idx);
            for slot in 0..36 {
                let (x, y) = state.slot_position(slot).unwrap();
                assert!(
                    !contains(rect, (x + 8.0, y + 8.0)),
                    "button {idx} covers slot {slot}"
                );
            }
        }
        // Paging stays below the six candidate rows, so it is reachable with many colours.
        state.set_candidates(
            (0..8)
                .map(|id| (id, format!("Colour {id}"), None))
                .collect(),
        );
        let next = state.button_rect(3);
        assert!(matches!(
            state.click((next[0] + 1.0, next[1] + 1.0), 0, 2),
            Action::Consumed
        ));
        assert_eq!(state.candidate_offset, 2);
    }

    // ScrollForgeScreen.onClose calls setSelectedSpell(SpellRegistry.none()), which sends
    // ScrollForgeSelectSpellPacket(blockPos, "irons_spellbooks:none"): x, y, z ints and a UTF
    // string.
    #[test]
    fn scroll_forge_close_resets_selected_spell_once() {
        let id = "irons_spellbooks:scroll_forge_menu";
        let mut state = State::open(id, &extra_for(Variant::IronsScrollForge))
            .unwrap()
            .unwrap();
        let Action::Send(channel, bytes) = state.close_action() else {
            panic!("expected the none-spell reset");
        };
        assert_eq!(channel, "irons_spellbooks:scroll_forge_select_spell");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.i32().unwrap(), 1);
        assert_eq!(r.i32().unwrap(), 64);
        assert_eq!(r.i32().unwrap(), 1);
        assert_eq!(r.string(32767).unwrap(), "irons_spellbooks:none");
        assert_eq!(r.remaining(), 0);
        assert!(matches!(state.close_action(), Action::Ignored));
        let mut without_pos = State::open(id, &[]).unwrap().unwrap();
        assert!(matches!(without_pos.close_action(), Action::Ignored));
        assert!(State::open(id, &[0; 7]).unwrap().is_err());
        assert!(State::open(id, &[0; 9]).unwrap().is_err());
    }

    // UncraftingScreen.init: CycleButtons at (40, 22) op 0, (40, 55) op 1, (121, 22) op 4 and
    // (121, 55) op 5; the mini ingredient buttons at (27, 56) op 2 and (27, 63) op 3 exist
    // only without disableIngredientSwitching. UncraftingGuiPacket writes the op as an int.
    #[test]
    fn tf_uncrafting_buttons_send_java_operation_ids() {
        fn tf_config(disable_ingredient_switching: bool) -> Vec<u8> {
            let mut w = Writer::new();
            w.f64(1.0);
            w.f64(1.0);
            w.bool(false);
            w.bool(disable_ingredient_switching);
            w.bool(false);
            w.bool(false);
            w.varint(0);
            w.bool(false);
            w.varint(0);
            w.bool(false);
            w.data
        }
        fn tf_op(state: &mut State, point: (f32, f32)) -> i32 {
            let Action::Send(channel, bytes) = state.click(point, 0, 1) else {
                panic!("expected UncraftingGuiPacket");
            };
            assert_eq!(channel, TF_SWITCH_UNCRAFTING_CHANNEL);
            assert_eq!(bytes.len(), 4);
            Reader::new(&bytes).i32().unwrap()
        }
        let mut state = State::open("twilightforest:uncrafting", &[])
            .unwrap()
            .unwrap();
        assert!(
            state
                .payload(TF_SYNC_UNCRAFTING_CHANNEL, &tf_config(false), 1)
                .unwrap()
        );
        assert_eq!(state.buttons().len(), 6);
        for (point, op) in [
            ((41.0, 23.0), 0),
            ((41.0, 56.0), 1),
            ((28.0, 57.0), 2),
            ((28.0, 64.0), 3),
            ((122.0, 23.0), 4),
            ((122.0, 56.0), 5),
        ] {
            assert_eq!(tf_op(&mut state, point), op);
        }
        assert!(
            state
                .payload(TF_SYNC_UNCRAFTING_CHANNEL, &tf_config(true), 1)
                .unwrap()
        );
        assert_eq!(state.buttons().len(), 4);
        assert_eq!(state.button_rect(2), [121.0, 22.0, 14.0, 9.0]);
        assert!(matches!(state.click((28.0, 57.0), 0, 1), Action::Ignored));
        assert_eq!(tf_op(&mut state, (122.0, 56.0)), 5);
    }

    // WorkbenchScreen.init places the craft ImageButton 72x18 at (9, 101); craft() sends the
    // chosen result and the shift flag, then WorkbenchMenu.reset clears the input selection.
    #[test]
    fn chipped_craft_resets_selection_like_workbench_menu() {
        let mut state = State::open("chipped:workbench", &[]).unwrap().unwrap();
        assert_eq!(state.button_rect(0), [9.0, 101.0, 72.0, 18.0]);
        for shift in [false, true] {
            assert!(matches!(state.click((87.0, 168.0), 0, 12), Action::Ignored));
            assert_eq!(state.selected_player_slot(), Some(9));
            state.set_candidates(vec![(
                4,
                "minecraft:mossy_stone_bricks".into(),
                Some(Stack::new(4, 1)),
            )]);
            assert!(matches!(
                state.click((184.0, 20.0), 0, 12),
                Action::Consumed
            ));
            let rect = state.button_rect(usize::from(shift));
            let Action::SendStack(channel, prefix, stack, suffix) =
                state.click((rect[0] + 1.0, rect[1] + 1.0), 0, 12)
            else {
                panic!("expected chipped craft");
            };
            assert_eq!(channel, "chipped:craft");
            assert!(prefix.is_empty());
            assert_eq!(stack, Some(Stack::new(4, 1)));
            assert_eq!(suffix, vec![u8::from(shift)]);
            assert_eq!(state.selected_player_slot(), None);
            assert!(state.candidates.is_empty());
            assert!(matches!(
                state.click((rect[0] + 1.0, rect[1] + 1.0), 0, 12),
                Action::Consumed
            ));
        }
        // Paging sits below the six candidate rows, so it still works with eight results.
        state.set_candidates((0..8).map(|id| (id, format!("Block {id}"), None)).collect());
        let next = state.button_rect(3);
        assert!(matches!(
            state.click((next[0] + 1.0, next[1] + 1.0), 0, 12),
            Action::Consumed
        ));
        assert_eq!(state.candidate_offset, 2);
    }

    // click() runs before slot clicks, so a button rect over a slot centre would steal it.
    #[test]
    fn changed_magic_menus_keep_buttons_off_slot_centres() {
        for id in [
            "apotheosis:salvage",
            "apotheosis:gem_cutting",
            "apotheosis:gem_case",
            "apothic_enchanting:raven_enchanting_table",
            "irons_lib:transmog_menu",
            "irons_spellbooks:scroll_forge_menu",
            "l2artifacts:filtered",
            "l2artifacts:recycle",
            "l2artifacts:upgrade",
            "l2artifacts:augment",
            "l2artifacts:shape",
            "industrialforegoing:transporter",
            "chipped:workbench",
            "twilightforest:uncrafting",
        ] {
            let variant = Variant::from_id(id).unwrap();
            let mut state = State::open(id, &extra_for(variant)).unwrap().unwrap();
            if variant == Variant::IfTransporter {
                state.sync_contents_count(40);
                state.set_machine_tag(&item_transporter_tag());
                assert_eq!(state.buttons().len(), 5);
            }
            let slots: Vec<usize> = (0..state.wire_slot_count())
                .filter_map(|wire| state.incoming_slot(wire))
                .collect();
            for idx in 0..state.buttons().len() {
                let rect = state.button_rect(idx);
                for &slot in &slots {
                    let (x, y) = state.slot_position(slot).unwrap();
                    assert!(
                        !contains(rect, (x + 8.0, y + 8.0)),
                        "{id} button {idx} covers slot {slot}"
                    );
                }
            }
        }
    }
}
