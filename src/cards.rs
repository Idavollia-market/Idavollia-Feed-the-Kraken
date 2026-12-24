//! 航海组件目录。卡种顺序与中文 TTS 图集格位相同，实物牌号仅供规则内部使用。

use alloc::{format, string::String, vec, vec::Vec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Role {
    Sailor,
    Pirate,
    Leader,
    Cultist,
}
impl Role {
    /// 本席阵营描述由私密发牌、皈依回执和视角投影共用。
    pub(crate) fn assignment(self) -> String {
        format!("你的阵营是{}", self.name())
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sailor => "水手",
            Self::Pirate => "海盗",
            Self::Leader => "邪教领袖",
            Self::Cultist => "教徒",
        }
    }
    pub(crate) fn asset(self) -> &'static str {
        match self {
            Self::Sailor => "sailor",
            Self::Pirate => "pirate",
            Self::Leader => "leader",
            Self::Cultist => "cultist",
        }
    }
}
impl Role {
    pub(crate) fn team(self) -> Self {
        if self == Self::Cultist {
            Self::Leader
        } else {
            self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Nav {
    Armed,
    Disarmed,
    RedRum,
    Uprising,
    Telescope,
    Mermaid,
    BlueRum,
}
impl Nav {
    pub(crate) const ALL: [Self; 7] = [
        Self::Armed,
        Self::Disarmed,
        Self::RedRum,
        Self::Uprising,
        Self::Telescope,
        Self::Mermaid,
        Self::BlueRum,
    ];
    pub(crate) fn asset(self) -> &'static str {
        match self {
            Self::Armed => "armed",
            Self::Disarmed => "disarmed",
            Self::RedRum => "red_rum",
            Self::Uprising => "uprising",
            Self::Telescope => "telescope",
            Self::Mermaid => "mermaid",
            Self::BlueRum => "blue_rum",
        }
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Armed => "西 · 武装",
            Self::Disarmed => "东 · 缴械",
            Self::RedRum => "西 · 醉酒",
            Self::Uprising => "北 · 教团起义",
            Self::Telescope => "西 · 望远镜",
            Self::Mermaid => "西 · 美人鱼",
            Self::BlueRum => "东 · 醉酒",
        }
    }
    pub(crate) fn direction(self) -> &'static str {
        match self {
            Self::BlueRum | Self::Disarmed => "东",
            Self::Uprising => "北",
            _ => "西",
        }
    }
    pub(crate) fn effect(self) -> &'static str {
        match self {
            Self::Armed => "领航员从公共储备领取一枚枪筹。",
            Self::Disarmed => "领航员交回一枚枪筹（若有）。",
            Self::RedRum => "由顺时针方向履历最少的其他合资格船员接任船长。",
            Self::Uprising => "翻开一张仪式牌并闭眼结算。",
            Self::Telescope => "船长指定一人私看牌库顶，可保留或暗弃。",
            Self::Mermaid => "船长指定一人私看打乱的最近三张暗弃牌。",
            Self::BlueRum => "由顺时针方向履历最少的其他合资格船员接任船长。",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Job {
    Mentor,
    Agitator,
    Lookout,
    Collector,
    Gunner,
    Balancer,
    Firebrand,
    Archivist,
    Gunsmith,
    Apothecary,
    Smuggler,
    Seaman,
    Peacemaker,
    Cook,
    Instigator,
    Captain,
    Minstrel,
    Witch,
    Strategist,
    Troublemaker,
    Thief,
    Advisor,
}
impl Job {
    pub(crate) const ALL: [Self; 22] = [
        Self::Mentor,
        Self::Agitator,
        Self::Lookout,
        Self::Collector,
        Self::Gunner,
        Self::Balancer,
        Self::Firebrand,
        Self::Archivist,
        Self::Gunsmith,
        Self::Apothecary,
        Self::Smuggler,
        Self::Seaman,
        Self::Peacemaker,
        Self::Cook,
        Self::Instigator,
        Self::Captain,
        Self::Minstrel,
        Self::Witch,
        Self::Strategist,
        Self::Troublemaker,
        Self::Thief,
        Self::Advisor,
    ];
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Mentor => "教授",
            Self::Agitator => "鼓动家",
            Self::Lookout => "眺望员",
            Self::Collector => "收债佬",
            Self::Gunner => "枪手",
            Self::Balancer => "制衡师",
            Self::Firebrand => "煽动者 · 降低门槛",
            Self::Archivist => "档案员",
            Self::Gunsmith => "枪匠",
            Self::Apothecary => "药师",
            Self::Smuggler => "走私佬",
            Self::Seaman => "水手员",
            Self::Peacemaker => "和事佬",
            Self::Cook => "主厨",
            Self::Instigator => "煽动者 · 追加筹码",
            Self::Captain => "船长",
            Self::Minstrel => "吟游诗人",
            Self::Witch => "巫师",
            Self::Strategist => "战略师",
            Self::Troublemaker => "捣蛋鬼",
            Self::Thief => "盗窃狂",
            Self::Advisor => "顾问",
        }
    }
    pub(crate) fn rule(self) -> &'static str {
        match self {
            Self::Mentor => "将一张已用的其他人物牌翻回暗面，使其可以再次发动。",
            Self::Agitator => "任命后指定两人，他们在下一次哗变须各亮至少一枚枪筹（若能参与）。",
            Self::Lookout => "私看牌库顶，选择放回或暗弃。",
            Self::Collector => "任命后，指定一名导航员向同队另外两人各交一枚枪筹。",
            Self::Gunner => "从公共储备取得两枚枪筹。",
            Self::Balancer => "任命后，本次哗变门槛降为一枚，每人至多展示一枚。",
            Self::Firebrand => "亮筹后将本次成功门槛减半，四舍五入。",
            Self::Archivist => "抽牌前选船长或中尉，该人可将第一次收到的导航牌弃掉，改抽两张。",
            Self::Gunsmith => "交回一枚枪筹翻牌。从此成功哗变后可以收回自己用过的一枚。",
            Self::Apothecary => "任命前，将一枚歇班牌移给另一位船员。",
            Self::Smuggler => "抽牌前选船长或中尉，让该人抽三张再保留一张。",
            Self::Seaman => "发导航牌前交换中尉和领航员的徽章。",
            Self::Peacemaker => "亮筹后让一人收回所亮枪筹，退出本次哗变。",
            Self::Cook => "任命后触发醉酒换任，新船长重新任命导航队。",
            Self::Instigator => {
                "亮筹后指定一名非船长船员，对方可把所有枪筹投入。若拒绝，本次哗变后将此牌翻回。"
            }
            Self::Captain => "立刻公开，成为首任船长，并另抽一张人物牌。",
            Self::Minstrel => "任命后指定两名船员，本次哗变不能参与。",
            Self::Witch => "打出黄色导航牌的回合，指定两人各向选定的一名船员支付一枚枪筹。",
            Self::Strategist => "亮筹后发动。若未成为新船长，收回自己用于本次哗变的枪筹。",
            Self::Troublemaker => "亮筹后指定一人，其每枚枪筹在本次哗变中计作两枚。",
            Self::Thief => "从另一名持有枪筹的船员处拿走一枚。",
            Self::Advisor => "船长任命前发动，由你指定下一任中尉，再由船长指定领航员。",
        }
    }
}
impl Job {
    pub(crate) fn asset(self) -> String {
        format!("job_{}", self as usize)
    }
}

/// 每张实体牌保留唯一序号。持牌人看到的点选编号在每次交接和洗日志时重新签发。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Card(pub(crate) u8);
impl Card {
    pub(crate) fn kind(self) -> Nav {
        match self.0 {
            0..=1 => Nav::Armed,
            2..=3 => Nav::Disarmed,
            4..=8 => Nav::RedRum,
            9..=14 => Nav::Uprising,
            15..=16 => Nav::Telescope,
            17..=18 => Nav::Mermaid,
            _ => Nav::BlueRum,
        }
    }
    pub(crate) fn deck(long: bool) -> Vec<Self> {
        (0..23)
            .filter(|id| long || !matches!(id, 0 | 1 | 14 | 22))
            .map(Self)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Ritual {
    Conversion,
    Search,
    Stash,
}
impl Ritual {
    pub(crate) fn deck() -> Vec<Self> {
        vec![
            Self::Conversion,
            Self::Conversion,
            Self::Conversion,
            Self::Search,
            Self::Stash,
        ]
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Conversion => "皈依教团",
            Self::Search => "教团搜查",
            Self::Stash => "教团军需",
        }
    }
}
