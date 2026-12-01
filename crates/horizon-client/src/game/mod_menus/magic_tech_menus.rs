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
pub(super) const TITANIUM_TILE_FIELD_CHANNEL: &str = "titanium:tile_field";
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
const VISIBLE_TRADES: usize = 7;
const TRADE_PREV: [f32; 4] = [8.0, 144.0, 40.0, 14.0];
const TRADE_NEXT: [f32; 4] = [52.0, 144.0, 40.0, 14.0];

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
            Self::ApothAugmenting => (176.0, 222.0),
            Self::ApothGemCase | Self::ApothLibrary => (176.0, 230.0),
            Self::L2Filtered | Self::L2Recycle | Self::L2Dissolve | Self::L2Shape => (210.0, 220.0),
            Self::SuppRedMerchant => (276.0, 166.0),
            Self::SolsAsterTable => (360.0, 272.0),
            Self::PipezExtract => (176.0, 196.0),
            Self::PipezFilter => (176.0, 222.0),
            Self::ChippedWorkbench => (256.0, 248.0),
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
}

impl State {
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
                    let _dir = r.varint()?;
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
                    let _dir = r.varint()?;
                    pipez_index = r.i32()?;
                    let _ = r.rest();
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
                (8.0, 8.0 + idx as f32 * 18.0)
            });
        }
        if slot == 504 && self.variant.has_offhand() {
            return Some((106.0, 238.0));
        }
        if (0..36).contains(&slot) {
            let (_, h) = self.variant.size();
            let (px, my, hy) = match self.variant {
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
            APOTHEOSIS_REROLL_CHANNEL
            | APOTHIC_STATS_CHANNEL
            | APOTHIC_INFO_CHANNEL
            | SUPP_SYNC_CANNON_CHANNEL
            | IF_TRANSPORTER_SYNC_CHANNEL
            | TITANIUM_TILE_FIELD_CHANNEL => {
                let _ = r.rest();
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
            APOTHIC_CLUE_CHANNEL => {
                let _slot = r.i32()?;
                let _ = r.rest();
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
                let success = if matches!(
                    channel,
                    SOLS_REROLL_RESULT_CHANNEL | SOLS_ASCENSION_RESULT_CHANNEL
                ) {
                    Some(r.bool()?)
                } else {
                    None
                };
                let name = comp_text(&tag_to_json(&r.nbt()?)).resolve_legacy().plain();
                self.preview_label = Some(if success == Some(false) {
                    format!("Could not update {name}")
                } else {
                    name
                });
                Ok(true)
            }
            SOLS_PHANTOM_SYNC_CHANNEL => {
                let _s0 = decode_slot_767(&mut r)?;
                let _s1 = decode_slot_767(&mut r)?;
                let _a0 = r.bool()?;
                let _a1 = r.bool()?;
                let _unlocked = r.bool()?;
                let _max = r.varint()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing sols phantom_slot_sync bytes"));
                }
                Ok(true)
            }
            SOLS_CONFIG_SYNC_CHANNEL => {
                let _ = r.rest();
                Ok(true)
            }
            SUPP_CONTROL_CANNON_CHANNEL => {
                if r.bool()? {
                    self.pos = Some(unpack_block_pos(r.i64()?));
                } else {
                    self.target_entity = Some(r.varint()?);
                }
                if r.remaining() != 0 {
                    return Err(Error::new(
                        "trailing supplementaries:s2c_control_cannon bytes",
                    ));
                }
                Ok(true)
            }
            IF_CONVEYOR_SYNC_CHANNEL => {
                self.pos = Some(unpack_block_pos(r.i64()?));
                self.target_entity = Some(r.i32()?);
                let _facing = r.string(32767)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing conveyor_splitting_sync_entity bytes"));
                }
                Ok(true)
            }
            TF_SYNC_UNCRAFTING_CHANNEL => {
                let _uncraft_mult = r.f64()?;
                let _repair_mult = r.f64()?;
                let _shapeless = r.bool()?;
                let _no_switch = r.bool()?;
                let _no_uncraft = r.bool()?;
                let _disabled = r.bool()?;
                let n1 = r.count(r.remaining())?;
                for _ in 0..n1 {
                    let _ = r.string(32767)?;
                }
                let _flip1 = r.bool()?;
                let n2 = r.count(r.remaining())?;
                for _ in 0..n2 {
                    let _ = r.string(32767)?;
                }
                let _flip2 = r.bool()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing twilightforest:sync_uncrafting_config"));
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::ApothSalvage => &[("salvage", "Salvage")],
            Variant::ApothGemCutting => &[("cut", "Cut")],
            Variant::ApothAugmenting => &[("upgrade", "Upgrade"), ("reroll", "Reroll")],
            Variant::ApothGemCase => &[("upgrade", "Upgrade Gem")],
            Variant::ApothEnchanting | Variant::ApothRavenEnchanting => {
                &[("e0", "Ench #1"), ("e1", "Ench #2"), ("e2", "Ench #3")]
            }
            Variant::ApothLibrary => &[("extract", "Extract")],
            Variant::IronsInscription => &[("inscribe", "Inscribe"), ("next", "Select #0")],
            Variant::IronsTransmog => &[("transmog", "Transmog"), ("action0", "Style #0")],
            Variant::L2Filtered => &[("up", "Up"), ("down", "Down")],
            Variant::L2Recycle => &[("recycle", "Recycle"), ("all", "All"), ("none", "None")],
            Variant::L2Upgrade | Variant::L2Augment => &[("apply", "Apply")],
            Variant::L2Dissolve => &[("dissolve", "Select #0")],
            Variant::MahouMysticCode => &[("switch", "Switch Slot")],
            Variant::SuppTrappedPresent => &[("pack", "Pack")],
            Variant::PipezExtract => &[("dist", "Dist"), ("mode", "Filter"), ("red", "Redstone")],
            Variant::PipezFilter => &[("back", "Back")],
            Variant::IfConveyor | Variant::IfTransporter => &[("btn0", "Toggle")],
            Variant::TfUncrafting => &[("prev", "Prev Recipe"), ("next", "Next Recipe")],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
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
        self.visible_trades()
            .enumerate()
            .flat_map(|(row, (_, trade))| {
                let [x, y, _, _] = Self::trade_rect(row);
                trade
                    .items
                    .iter()
                    .zip([x + 2.0, x + 20.0, x + 60.0])
                    .filter_map(move |(item, x)| Some((item.as_ref()?, x, y)))
            })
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
        if button != 0 {
            return Action::Ignored;
        }
        if self.variant == Variant::SuppRedMerchant {
            return self.click_trade(point);
        }
        for (idx, &(act, _)) in self.buttons().iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                return match (self.variant, act) {
                    (Variant::ApothSalvage | Variant::ApothGemCutting, _) => Action::Button(0),
                    (Variant::ApothAugmenting, "upgrade") => Action::Button(0),
                    (Variant::ApothAugmenting, "reroll") => Action::Button(1),
                    (Variant::ApothGemCase, _) | (Variant::ApothLibrary, _) => {
                        let mut w = Writer::new();
                        w.i32(container_id);
                        w.i32(1);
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
                    (
                        Variant::IronsInscription | Variant::IronsTransmog,
                        "inscribe" | "transmog",
                    ) => Action::Button(-1),
                    (Variant::IronsInscription | Variant::IronsTransmog, _) => Action::Button(0),
                    (Variant::L2Filtered, "up") => Action::Button(100),
                    (Variant::L2Filtered, "down") => Action::Button(101),
                    (Variant::L2Recycle, "recycle") => Action::Button(50),
                    (Variant::L2Recycle, "all") => Action::Button(51),
                    (Variant::L2Recycle, "none") => Action::Button(52),
                    (Variant::L2Upgrade | Variant::L2Augment, _) => Action::Button(0),
                    (Variant::L2Dissolve, _) => Action::Button(2),
                    (Variant::MahouMysticCode, _) => {
                        let mut w = Writer::new();
                        w.i32(0);
                        Action::Send(MAHOU_SWITCH_CHANNEL, w.data)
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
                    (Variant::PipezFilter, _) => {
                        let mut w = Writer::new();
                        w.i32(self.pipez_index);
                        Action::Send(PIPEZ_OPEN_EXTRACT_CHANNEL, w.data)
                    }
                    (Variant::IfConveyor | Variant::IfTransporter, _) => {
                        let Some(raw) = self.pos_raw else {
                            return Action::Ignored;
                        };
                        let mut w = Writer::new();
                        w.i64(raw);
                        w.i32(0);
                        w.i32(self.facing);
                        w.nbt(&Tag::Compound(Default::default()));
                        let ch = if self.variant == Variant::IfConveyor {
                            IF_CONVEYOR_BTN_CHANNEL
                        } else {
                            IF_TRANSPORTER_BTN_CHANNEL
                        };
                        Action::Send(ch, w.data)
                    }
                    (Variant::TfUncrafting, act) => {
                        let mut w = Writer::new();
                        w.i32(i32::from(act == "next"));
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
        self.buttons()
            .iter()
            .enumerate()
            .map(|(idx, (id, label))| {
                let [x, y, w, h] = self.button_rect(idx);
                Node {
                    id: format!("{}-{id}", self.variant.id()),
                    kind: Kind::Button,
                    label: Some((*label).to_owned()),
                    rect: [ox + x, oy + y, w, h],
                    enabled: true,
                }
            })
            .collect()
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
        cursor: (f32, f32),
    ) {
        let (w, h) = self.variant.size();
        recessed_panel(batch, atlas, [ox, oy, w, h], 0xffc6c6c6);
        let heading = if title.is_empty() {
            self.variant.id()
        } else {
            title
        };
        batch.text(atlas, heading, ox + 8.0, oy + 6.0, 0xff404040, false);
        let point = (cursor.0 - ox, cursor.1 - oy);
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
            batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, 0xff202020, false);
        }
    }
}

#[cfg(test)]
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    Some(tests::extra_for(Variant::from_id(id)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;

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
        assert!(sols.payload(SOLS_MILESTONE_CHANNEL, &sp2.data, 1).unwrap());
        assert_eq!(sols.preview_label.as_deref(), Some("Tier 2"));
        assert_eq!(sols.slot_position(300), Some((243.0, 67.0)));
        assert_eq!(sols.slot_position(9), Some((154.0, 184.0)));
        let mut result = Writer::new();
        result.bool(false);
        result.nbt(&Tag::String("Relic".into()));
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
}
