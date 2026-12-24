//! 双面海图。以蟹岛为原点，用半格行距表示实物图上的六角格和同向箭头。

use crate::cards::{Nav, Role};
use alloc::{format, string::String};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Hex {
    pub(crate) x: i8,
    pub(crate) y: i8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Site {
    Search,
    Flog,
    Silence,
    Feed,
}
impl Site {
    pub(crate) fn effect(self) -> &'static str {
        match self {
            Self::Search => "船长私查一名船员的身份，该船员免疫皈依。",
            Self::Flog => "公开排除目标的一个阵营，目标免疫皈依。",
            Self::Silence => "船长指定一人禁言，之后不能接任船长。",
            Self::Feed => "船长指定一人离船。若选中领袖，教团立即获胜，后续效果取消。",
        }
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Search => "船舱搜查",
            Self::Flog => "鞭刑",
            Self::Silence => "割舌",
            Self::Feed => "喂海怪",
        }
    }
}

impl Hex {
    pub(crate) fn advance(self, long: bool, card: Nav) -> Self {
        let dir = match card {
            Nav::BlueRum | Nav::Disarmed => 1,
            Nav::Uprising => 0,
            _ => -1,
        };
        let side = self.x.signum();
        let shift = if long { 2 } else { 0 };
        let row = self.y - shift;
        let dx = if self.x == 0 && row == 2 && dir == 0 {
            // 中央岛南侧的黄、红箭头都指向西北。
            -1
        } else if (self.x.abs() == 2 && row == 2 || long && self.x.abs() == 1 && self.y == 1)
            && dir == side
        {
            0
        } else if self.x.abs() >= 2 && row + self.x.abs() == 8 {
            // 两湾沿岸：本色正北入港，另外两色共用向内的斜箭头。
            if dir == side { 0 } else { -side }
        } else {
            dir
        };
        Self {
            x: self.x + dx,
            y: self.y + if dx == 0 { 2 } else { 1 },
        }
    }
    pub(crate) fn port(self, long: bool) -> Option<Role> {
        if self.y + self.x.abs() < if long { 12 } else { 10 } {
            return None;
        }
        Some(match self.x.signum() {
            -1 => Role::Pirate,
            1 => Role::Sailor,
            _ => Role::Leader,
        })
    }
    pub(crate) fn site(self, long: bool) -> Option<Site> {
        match (long, self.x, self.y) {
            (false, -2, 4) | (false, -1 | 1, 3) | (true, -2 | 0, 4) | (true, -1 | 1, 3) => {
                Some(Site::Search)
            }
            (true, -1 | 1, 7) => Some(Site::Flog),
            (true, 0, 6) => Some(Site::Silence),
            (false, -1 | 1, 7) | (true, -1 | 1, 9) | (true, 0, 10) => Some(Site::Feed),
            _ => None,
        }
    }
    pub(crate) fn supplied(self) -> bool {
        self.y + self.x.abs() >= 8
    }
    pub(crate) fn name(self, long: bool) -> String {
        if let Some(port) = self.port(long) {
            return match port {
                Role::Pirate => "深红湾",
                Role::Sailor => "蓝水湾",
                _ => "北方海怪",
            }
            .into();
        }
        if self == Self::default() {
            return "蟹岛".into();
        }
        format!(
            "{}{} · {}",
            (b'D' as i8 + self.x) as u8 as char,
            self.y,
            self.site(long).map_or("外海", Site::name)
        )
    }
    /// 返回贴图内的千分比坐标，两张中文原图的纵横比与起点不同。
    pub(crate) fn point(self, long: bool) -> [i32; 2] {
        let (cx, cy, dx, dy, h) = if long {
            (700, 1221, 162, 93, 1372)
        } else {
            (707, 1152, 160, 93, 1398)
        };
        [
            (cx + i32::from(self.x) * dx) * 1000 / 1400,
            (cy - i32::from(self.y) * dy) * 1000 / h,
        ]
    }
}
