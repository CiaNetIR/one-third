//! The fleet of the hangar: 34 aircraft with their own flight profile and
//! Persian specification sheet.

use aircraft_systems::TurbofanSpec;
use flight_model::{Airframe, LandingGear, Strut};
use glam::DVec3;

use crate::{Craft, Loadout};

/// Role of an aircraft, which decides its weapons and its best game modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Air-superiority or multirole fighter.
    Fighter,
    /// Heavy bomber with a large bomb load and gentle handling.
    Bomber,
    /// Fast reconnaissance aircraft.
    Recon,
    /// Rocket or scramjet research aircraft.
    Experimental,
}

/// Whether the aircraft has its own three-dimensional model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStatus {
    /// Wave 1: a dedicated Blender model.
    Dedicated,
    /// Listed with full specs and flight profile; the dedicated model is queued.
    Queued,
}

impl ModelStatus {
    /// Badge shown in the hangar.
    pub fn badge(self) -> &'static str {
        match self {
            Self::Dedicated => "مدل اختصاصی آماده",
            Self::Queued => "در صف مدل‌سازی اختصاصی",
        }
    }
}

/// One aircraft of the hangar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aircraft {
    /// Name in Latin letters.
    pub name: &'static str,
    /// Name in Persian.
    pub persian: &'static str,
    /// Country of the maker.
    pub country: &'static str,
    /// Class, in Persian.
    pub class: &'static str,
    /// Engines, in Persian.
    pub engines: &'static str,
    /// Weapons, in Persian.
    pub weapons: &'static str,
    /// Highest Mach number in level flight.
    pub max_mach: f64,
    /// Service ceiling, in metres.
    pub ceiling: f64,
    /// Empty mass, in kilograms.
    pub mass: f64,
    /// Thrust of all engines with afterburner (or full power), in newtons.
    pub thrust: f64,
    /// Share of the thrust without afterburner.
    pub dry_share: f64,
    /// Wing area, in square metres.
    pub wing_area: f64,
    /// Wing span, in metres.
    pub span: f64,
    /// Structural load limit, in g.
    pub max_g: f64,
    /// Highest roll rate, in radians per second.
    pub roll_rate: f64,
    /// Internal fuel, in kilograms.
    pub fuel: f64,
    /// Fuel consumption relative to the multirole fighter.
    pub burn: f64,
    /// Role of the aircraft.
    pub role: Role,
    /// Whether the dedicated model exists.
    pub status: ModelStatus,
    /// File name of the dedicated model, without folder and extension.
    pub model: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
const fn plane(
    name: &'static str,
    persian: &'static str,
    country: &'static str,
    class: &'static str,
    engines: &'static str,
    weapons: &'static str,
    max_mach: f64,
    ceiling: f64,
    mass: f64,
    thrust: f64,
    dry_share: f64,
    wing_area: f64,
    span: f64,
    max_g: f64,
    roll_rate: f64,
    fuel: f64,
    burn: f64,
    role: Role,
    model: Option<&'static str>,
) -> Aircraft {
    Aircraft {
        name,
        persian,
        country,
        class,
        engines,
        weapons,
        max_mach,
        ceiling,
        mass,
        thrust,
        dry_share,
        wing_area,
        span,
        max_g,
        roll_rate,
        fuel,
        burn,
        role,
        status: if model.is_some() {
            ModelStatus::Dedicated
        } else {
            ModelStatus::Queued
        },
        model,
    }
}

use Role::{Bomber, Experimental, Fighter, Recon};

/// Every aircraft of the hangar, in the order of the list.
pub const FLEET: [Aircraft; 34] = [
    plane(
        "F-14 Tomcat",
        "اف-۱۴ تامکت",
        "ایالات متحده",
        "جنگندهٔ رهگیر با بال متغیر",
        "۲ موتور توربوفن TF30 یا F110",
        "مسلسل ۲۰ میلی‌متری، موشک فینیکس، اسپارو و سایدوایندر",
        2.34,
        15_200.0,
        19_800.0,
        250_000.0,
        0.62,
        52.5,
        19.5,
        7.5,
        3.4,
        7_350.0,
        1.05,
        Fighter,
        Some("f14_tomcat"),
    ),
    plane(
        "F-15 Eagle",
        "اف-۱۵ ایگل",
        "ایالات متحده",
        "جنگندهٔ برتری هوایی",
        "۲ موتور توربوفن F100",
        "مسلسل ۲۰ میلی‌متری، ۸ موشک هوا‌به‌هوا",
        2.5,
        20_000.0,
        12_700.0,
        211_000.0,
        0.62,
        56.5,
        13.0,
        9.0,
        4.2,
        6_100.0,
        0.95,
        Fighter,
        Some("f15_eagle"),
    ),
    plane(
        "F-16 Fighting Falcon",
        "اف-۱۶ فایتینگ فالکن",
        "ایالات متحده",
        "جنگندهٔ چندمنظورهٔ سبک",
        "۱ موتور توربوفن F110",
        "مسلسل ۲۰ میلی‌متری، ۶ موشک",
        2.05,
        15_200.0,
        8_570.0,
        129_000.0,
        0.60,
        27.9,
        9.96,
        9.0,
        5.0,
        3_200.0,
        0.62,
        Fighter,
        Some("f16_falcon"),
    ),
    plane(
        "F/A-18E Super Hornet",
        "اف/ای-۱۸ئی سوپر هورنت",
        "ایالات متحده",
        "جنگندهٔ چندمنظورهٔ ناونشین",
        "۲ موتور توربوفن F414",
        "مسلسل ۲۰ میلی‌متری، موشک و بمب",
        1.8,
        15_000.0,
        14_550.0,
        196_000.0,
        0.64,
        46.5,
        13.6,
        7.5,
        3.8,
        6_780.0,
        0.95,
        Fighter,
        Some("fa18_hornet"),
    ),
    plane(
        "F-22 Raptor",
        "اف-۲۲ رپتور",
        "ایالات متحده",
        "جنگندهٔ پنهان‌کار برتری هوایی",
        "۲ موتور توربوفن F119 با بردار رانش",
        "مسلسل ۲۰ میلی‌متری، موشک در دهلیز داخلی",
        2.25,
        19_800.0,
        19_700.0,
        312_000.0,
        0.74,
        78.0,
        13.6,
        9.0,
        4.6,
        8_200.0,
        1.0,
        Fighter,
        Some("f22_raptor"),
    ),
    plane(
        "F-35 Lightning II",
        "اف-۳۵ لایتنینگ ۲",
        "ایالات متحده",
        "جنگندهٔ پنهان‌کار چندمنظوره",
        "۱ موتور توربوفن F135",
        "مسلسل ۲۵ میلی‌متری، موشک و بمب داخلی",
        1.6,
        15_200.0,
        13_300.0,
        191_000.0,
        0.67,
        42.7,
        10.7,
        9.0,
        3.6,
        8_280.0,
        0.8,
        Fighter,
        Some("f35_lightning"),
    ),
    plane(
        "F-5 Tiger II",
        "اف-۵ تایگر ۲",
        "ایالات متحده",
        "جنگندهٔ سبک",
        "۲ موتور توربوجت J85",
        "۲ مسلسل ۲۰ میلی‌متری، ۲ موشک",
        1.6,
        15_800.0,
        4_350.0,
        44_400.0,
        0.66,
        17.3,
        8.1,
        7.3,
        5.2,
        2_000.0,
        0.45,
        Fighter,
        Some("f5_tiger"),
    ),
    plane(
        "F-4 Phantom II",
        "اف-۴ فانتوم ۲",
        "ایالات متحده",
        "جنگندهٔ رهگیر سنگین",
        "۲ موتور توربوجت J79",
        "مسلسل ۲۰ میلی‌متری، ۸ موشک",
        2.2,
        18_300.0,
        13_750.0,
        160_000.0,
        0.66,
        49.2,
        11.7,
        8.5,
        3.2,
        6_000.0,
        1.1,
        Fighter,
        Some("f4_phantom"),
    ),
    plane(
        "A-10 Thunderbolt II",
        "ای-۱۰ تاندربولت ۲",
        "ایالات متحده",
        "هواپیمای پشتیبانی نزدیک",
        "۲ موتور توربوفن TF34",
        "مسلسل ۳۰ میلی‌متری گاتلینگ، بمب و موشک",
        0.7,
        13_700.0,
        11_320.0,
        80_600.0,
        1.0,
        47.0,
        17.5,
        7.3,
        2.6,
        4_850.0,
        0.5,
        Fighter,
        Some("a10_warthog"),
    ),
    plane(
        "B-2 Spirit",
        "بی-۲ اسپیریت",
        "ایالات متحده",
        "بمب‌افکن پنهان‌کار بال‌پرنده",
        "۴ موتور توربوفن F118",
        "تا ۱۸ تن بمب در دهلیز داخلی",
        0.95,
        15_200.0,
        71_700.0,
        308_000.0,
        1.0,
        478.0,
        52.4,
        2.5,
        1.1,
        75_000.0,
        1.6,
        Bomber,
        Some("b2_spirit"),
    ),
    plane(
        "B-1B Lancer",
        "بی-۱بی لنسر",
        "ایالات متحده",
        "بمب‌افکن راهبردی با بال متغیر",
        "۴ موتور توربوفن F101",
        "تا ۳۴ تن بمب و موشک کروز",
        1.25,
        18_000.0,
        87_100.0,
        536_000.0,
        0.75,
        181.0,
        41.8,
        3.0,
        1.3,
        88_000.0,
        2.2,
        Bomber,
        Some("b1b_lancer"),
    ),
    plane(
        "B-52 Stratofortress",
        "بی-۵۲ استراتوفورترس",
        "ایالات متحده",
        "بمب‌افکن راهبردی سنگین",
        "۸ موتور توربوفن TF33",
        "تا ۳۱ تن بمب و موشک کروز",
        0.86,
        15_000.0,
        83_250.0,
        608_000.0,
        1.0,
        370.0,
        56.4,
        2.5,
        0.8,
        140_000.0,
        2.6,
        Bomber,
        Some("b52_stratofortress"),
    ),
    plane(
        "B-21 Raider",
        "بی-۲۱ ریدر",
        "ایالات متحده",
        "بمب‌افکن پنهان‌کار نسل بعد",
        "موتورهای توربوفن پنهان",
        "بمب‌های هدایت‌شونده در دهلیز داخلی",
        0.95,
        15_200.0,
        60_000.0,
        280_000.0,
        1.0,
        420.0,
        45.0,
        2.5,
        1.2,
        60_000.0,
        1.4,
        Bomber,
        Some("b21_raider"),
    ),
    plane(
        "MiG-29 Fulcrum",
        "میگ-۲۹ فالکروم",
        "روسیه",
        "جنگندهٔ برتری هوایی",
        "۲ موتور توربوفن RD-33",
        "مسلسل ۳۰ میلی‌متری، ۶ موشک",
        2.25,
        18_000.0,
        11_000.0,
        162_800.0,
        0.62,
        38.0,
        11.4,
        9.0,
        4.4,
        3_500.0,
        0.9,
        Fighter,
        Some("mig29_fulcrum"),
    ),
    plane(
        "MiG-31 Foxhound",
        "میگ-۳۱ فاکس‌هاند",
        "روسیه",
        "رهگیر دوربرد",
        "۲ موتور توربوفن D-30F6",
        "مسلسل ۲۳ میلی‌متری، موشک دوربرد",
        2.83,
        20_600.0,
        21_820.0,
        304_000.0,
        0.62,
        61.6,
        13.5,
        5.0,
        2.4,
        16_350.0,
        1.5,
        Fighter,
        Some("mig31_foxhound"),
    ),
    plane(
        "Su-27 Flanker",
        "سوخو-۲۷ فلانکر",
        "روسیه",
        "جنگندهٔ برتری هوایی",
        "۲ موتور توربوفن AL-31F",
        "مسلسل ۳۰ میلی‌متری، ۱۰ موشک",
        2.35,
        19_000.0,
        16_380.0,
        245_000.0,
        0.62,
        62.0,
        14.7,
        9.0,
        4.0,
        9_400.0,
        1.1,
        Fighter,
        Some("su27_flanker"),
    ),
    plane(
        "Su-30 Flanker-C",
        "سوخو-۳۰ فلانکر-سی",
        "روسیه",
        "جنگندهٔ چندمنظورهٔ دونفره",
        "۲ موتور توربوفن AL-31FP",
        "مسلسل ۳۰ میلی‌متری، موشک و بمب",
        2.0,
        17_300.0,
        17_700.0,
        245_000.0,
        0.62,
        62.0,
        14.7,
        9.0,
        3.8,
        9_640.0,
        1.15,
        Fighter,
        Some("su30_flanker"),
    ),
    plane(
        "Su-33 Flanker-D",
        "سوخو-۳۳ فلانکر-دی",
        "روسیه",
        "جنگندهٔ ناونشین",
        "۲ موتور توربوفن AL-31F",
        "مسلسل ۳۰ میلی‌متری، ۱۲ جایگاه تسلیحات",
        2.17,
        17_000.0,
        18_400.0,
        250_000.0,
        0.62,
        67.8,
        14.7,
        8.0,
        3.6,
        9_500.0,
        1.15,
        Fighter,
        Some("su33_flanker"),
    ),
    plane(
        "Su-35 Flanker-E",
        "سوخو-۳۵ فلانکر-ئی",
        "روسیه",
        "جنگندهٔ چندمنظوره با بردار رانش",
        "۲ موتور توربوفن AL-41F1S",
        "مسلسل ۳۰ میلی‌متری، ۱۲ جایگاه تسلیحات",
        2.25,
        18_000.0,
        19_000.0,
        284_000.0,
        0.62,
        62.0,
        15.3,
        9.0,
        4.3,
        11_500.0,
        1.2,
        Fighter,
        Some("su35_flanker"),
    ),
    plane(
        "Su-57 Felon",
        "سوخو-۵۷ فلون",
        "روسیه",
        "جنگندهٔ پنهان‌کار چندمنظوره",
        "۲ موتور توربوفن AL-41F1 با بردار رانش",
        "مسلسل ۳۰ میلی‌متری، موشک در دهلیز داخلی",
        2.0,
        20_000.0,
        18_500.0,
        294_000.0,
        0.64,
        78.8,
        14.1,
        9.0,
        4.5,
        10_300.0,
        1.1,
        Fighter,
        Some("su57_felon"),
    ),
    plane(
        "Dassault Rafale",
        "داسو رافال",
        "فرانسه",
        "جنگندهٔ چندمنظوره با کانارد",
        "۲ موتور توربوفن M88",
        "مسلسل ۳۰ میلی‌متری، موشک و بمب",
        1.8,
        15_200.0,
        10_300.0,
        150_000.0,
        0.67,
        45.7,
        10.9,
        9.0,
        4.4,
        4_700.0,
        0.8,
        Fighter,
        Some("rafale"),
    ),
    plane(
        "Eurofighter Typhoon",
        "یوروفایتر تایفون",
        "بریتانیا، آلمان، ایتالیا، اسپانیا",
        "جنگندهٔ چندمنظوره با کانارد",
        "۲ موتور توربوفن EJ200",
        "مسلسل ۲۷ میلی‌متری، موشک و بمب",
        2.0,
        19_800.0,
        11_000.0,
        180_000.0,
        0.67,
        51.2,
        11.0,
        9.0,
        4.6,
        5_000.0,
        0.85,
        Fighter,
        Some("typhoon"),
    ),
    plane(
        "Saab JAS 39 Gripen",
        "ساب جاس ۳۹ گریپن",
        "سوئد",
        "جنگندهٔ چندمنظورهٔ سبک",
        "۱ موتور توربوفن RM12",
        "مسلسل ۲۷ میلی‌متری، موشک و بمب",
        2.0,
        15_200.0,
        6_800.0,
        80_500.0,
        0.67,
        30.0,
        8.4,
        9.0,
        4.8,
        3_000.0,
        0.55,
        Fighter,
        Some("gripen"),
    ),
    plane(
        "Mirage 2000",
        "میراژ ۲۰۰۰",
        "فرانسه",
        "جنگندهٔ بال دلتا",
        "۱ موتور توربوفن M53",
        "۲ مسلسل ۳۰ میلی‌متری، موشک و بمب",
        2.2,
        17_000.0,
        7_500.0,
        95_100.0,
        0.68,
        41.0,
        9.1,
        9.0,
        4.5,
        3_160.0,
        0.7,
        Fighter,
        Some("mirage_2000"),
    ),
    plane(
        "Panavia Tornado",
        "پاناویا تورنادو",
        "بریتانیا، آلمان، ایتالیا",
        "جنگندهٔ تهاجمی با بال متغیر",
        "۲ موتور توربوفن RB199",
        "۲ مسلسل ۲۷ میلی‌متری، بمب و موشک",
        2.2,
        15_200.0,
        13_890.0,
        146_000.0,
        0.60,
        26.6,
        13.9,
        7.5,
        3.4,
        4_800.0,
        0.9,
        Fighter,
        Some("tornado"),
    ),
    plane(
        "Chengdu J-10C",
        "چنگدو جی-۱۰سی",
        "چین",
        "جنگندهٔ چندمنظوره با کانارد",
        "۱ موتور توربوفن WS-10",
        "مسلسل ۲۳ میلی‌متری، موشک و بمب",
        1.8,
        18_000.0,
        9_750.0,
        135_000.0,
        0.66,
        33.0,
        9.8,
        9.0,
        4.5,
        4_500.0,
        0.7,
        Fighter,
        Some("j10c"),
    ),
    plane(
        "Chengdu J-20",
        "چنگدو جی-۲۰",
        "چین",
        "جنگندهٔ پنهان‌کار سنگین",
        "۲ موتور توربوفن WS-10C",
        "موشک در دهلیز داخلی",
        2.0,
        20_000.0,
        17_000.0,
        284_000.0,
        0.63,
        73.0,
        13.0,
        9.0,
        3.9,
        11_000.0,
        1.1,
        Fighter,
        Some("j20_mighty_dragon"),
    ),
    plane(
        "Shenyang J-35",
        "شن‌یانگ جی-۳۵",
        "چین",
        "جنگندهٔ پنهان‌کار ناونشین",
        "۲ موتور توربوفن WS-19",
        "موشک در دهلیز داخلی",
        1.8,
        16_000.0,
        15_000.0,
        230_000.0,
        0.64,
        55.0,
        12.0,
        9.0,
        4.0,
        8_000.0,
        1.0,
        Fighter,
        Some("j35"),
    ),
    plane(
        "Mitsubishi F-2",
        "میتسوبیشی اف-۲",
        "ژاپن",
        "جنگندهٔ چندمنظوره",
        "۱ موتور توربوفن F110",
        "مسلسل ۲۰ میلی‌متری، موشک ضدکشتی",
        2.0,
        18_000.0,
        9_530.0,
        131_000.0,
        0.60,
        34.8,
        11.1,
        9.0,
        4.6,
        3_600.0,
        0.65,
        Fighter,
        Some("f2"),
    ),
    plane(
        "North American X-15",
        "ایکس-۱۵",
        "ایالات متحده",
        "هواپیمای آزمایشی موشکی",
        "۱ موتور موشکی XLR99",
        "بدون تسلیحات",
        6.7,
        108_000.0,
        6_620.0,
        313_000.0,
        1.0,
        18.6,
        6.8,
        5.0,
        2.2,
        8_100.0,
        3.0,
        Experimental,
        Some("x15"),
    ),
    plane(
        "Lockheed SR-71 Blackbird",
        "اس‌آر-۷۱ بلک‌برد",
        "ایالات متحده",
        "هواپیمای شناسایی مافوق‌صوت",
        "۲ موتور توربوجت رم‌جت J58",
        "بدون تسلیحات",
        3.3,
        25_900.0,
        30_600.0,
        302_000.0,
        0.66,
        170.0,
        16.9,
        3.5,
        1.6,
        36_000.0,
        1.8,
        Recon,
        Some("sr71_blackbird"),
    ),
    plane(
        "NASA X-43A",
        "ایکس-۴۳ای",
        "ایالات متحده",
        "هواپیمای آزمایشی اسکرم‌جت",
        "۱ موتور اسکرم‌جت",
        "بدون تسلیحات",
        9.6,
        33_500.0,
        1_300.0,
        30_000.0,
        1.0,
        5.0,
        1.5,
        4.0,
        2.0,
        700.0,
        0.6,
        Experimental,
        Some("x43a"),
    ),
    plane(
        "Boeing X-51A Waverider",
        "ایکس-۵۱ای ویوریدر",
        "ایالات متحده",
        "هواپیمای آزمایشی اسکرم‌جت",
        "۱ موتور اسکرم‌جت SJY61",
        "بدون تسلیحات",
        5.1,
        21_300.0,
        1_800.0,
        36_000.0,
        1.0,
        6.0,
        2.0,
        4.0,
        2.0,
        900.0,
        0.7,
        Experimental,
        Some("x51a_waverider"),
    ),
    plane(
        "X-99 Phantom",
        "ایکس-۹۹ فانتوم",
        "سیانت (تخیلی)",
        "جنگندهٔ پنهان‌کار هایپرسونیک آینده‌نگر",
        "۲ موتور پلاسمایی اسکرم‌جت فرضی",
        "توپ پلاسما و موشک‌های هایپرسونیک",
        10.5,
        60_000.0,
        16_000.0,
        640_000.0,
        0.8,
        96.0,
        15.0,
        9.0,
        4.0,
        14_000.0,
        1.3,
        Experimental,
        Some("x99_phantom"),
    ),
];

/// Number of aircraft in the hangar.
pub const COUNT: usize = FLEET.len();

/// Index of the X-99 Phantom.
pub const X99: usize = 33;

/// Aircraft by index; out-of-range indexes give the first aircraft.
pub fn aircraft(index: usize) -> &'static Aircraft {
    FLEET.get(index).unwrap_or(&FLEET[0])
}

/// Base type whose gear, hull and cockpit an aircraft uses.
pub fn base_craft(index: usize) -> Craft {
    let _ = index;
    Craft::Fighter
}

impl Aircraft {
    /// Aerodynamic data scaled from the multirole fighter.
    pub fn airframe(&self) -> Airframe {
        let base = Airframe::MULTIROLE;
        let scale = (self.mass / base.empty_mass).max(0.20);
        let span_ratio = (self.span / base.span).max(0.55);
        // Wave drag falls as the design Mach number grows, so hypersonic
        // aircraft keep accelerating where fighters stop.
        let wave = base.wave_drag * (2.0 / self.max_mach.max(0.6)).powf(3.2);
        Airframe {
            empty_mass: self.mass,
            inertia: base.inertia * scale * span_ratio.powi(2),
            wing_area: self.wing_area,
            span: self.span,
            chord: self.wing_area / self.span,
            wave_drag: wave,
            drag_increment: if self.role == Role::Bomber {
                0.002
            } else {
                base.drag_increment
            },
            max_load_factor: self.max_g,
            max_roll_rate: self.roll_rate,
            max_angle_of_attack: if self.role == Role::Bomber {
                0.30
            } else {
                base.max_angle_of_attack
            },
            // Bombers carry powerful high-lift flaps, so they lift off within
            // the runway despite their wing loading.
            flap_lift: if self.role == Role::Bomber {
                0.85
            } else {
                base.flap_lift
            },
            ..base
        }
    }

    /// Propulsion of all engines together.
    pub fn engine(&self) -> TurbofanSpec {
        let base = TurbofanSpec::MULTIROLE;
        TurbofanSpec {
            dry_thrust: self.thrust * self.dry_share,
            afterburner_thrust: self.thrust,
            dry_consumption: base.dry_consumption * self.burn,
            afterburner_consumption: base.afterburner_consumption * self.burn,
            spool_time: if self.role == Role::Bomber {
                2.4
            } else {
                base.spool_time
            },
            rocket: self.role == Role::Experimental,
        }
    }

    /// Weapons that match the class.
    pub fn loadout(&self) -> Loadout {
        let player = Loadout::PLAYER;
        match self.role {
            Role::Fighter => {
                let heavy = self.mass > 18_000.0;
                Loadout {
                    infrared: if heavy {
                        player.infrared + 2
                    } else {
                        player.infrared
                    },
                    radar: if heavy {
                        player.radar + 2
                    } else {
                        player.radar
                    },
                    ..player
                }
            }
            Role::Bomber => Loadout {
                rounds: 0,
                infrared: 0,
                radar: 24,
                flares: player.flares + 30,
                ..player
            },
            Role::Recon => Loadout::NONE,
            Role::Experimental => {
                if self.model == Some("x99_phantom") {
                    Loadout {
                        rounds: player.rounds,
                        round_damage: player.round_damage * 1.6,
                        infrared: player.infrared + 4,
                        radar: player.radar + 4,
                        ..player
                    }
                } else {
                    Loadout::NONE
                }
            }
        }
    }

    /// Whether this aircraft is the fictional X-99 Phantom.
    pub fn is_x99(&self) -> bool {
        self.model == Some("x99_phantom")
    }
}

/// Share of the gross mass that rests on the nose gear when parked.
const NOSE_SHARE: f64 = 0.12;
/// Damping ratio of the oleo struts: firm, without bouncing back.
const DAMPING_RATIO: f64 = 0.75;

/// A strut sized for the share of the weight it carries.
fn strut(contact: DVec3, held_mass: f64, omega: f64, stroke: f64, main: bool) -> Strut {
    // k = m·ω² puts the bounce frequency at ω; c = 2·ζ·√(k·m) sets the damping.
    let stiffness = held_mass * omega * omega;
    Strut {
        contact,
        stiffness,
        damping: 2.0 * DAMPING_RATIO * (stiffness * held_mass).sqrt(),
        stroke,
        steers: !main,
        brakes: main,
    }
}

impl Aircraft {
    /// Landing gear sized for this aircraft's mass, span and role.
    ///
    /// The track grows with the span, the legs with the mass, and the spring
    /// rates follow `k = m·ω²` with a bounce frequency that is lower for heavy
    /// aircraft. The gear is always tall enough to keep the belly of the
    /// fighter hull off the runway.
    pub fn landing_gear(&self, extended: bool) -> LandingGear {
        let gross = self.mass + 0.5 * self.fuel;
        // Bounce frequency in rad/s: about 1.4 Hz for light jets, 1 Hz for bombers.
        let omega = (9.0 * (12_000.0 / gross).powf(0.12)).clamp(6.0, 11.0);
        let belly = crate::Craft::Fighter.belly();
        // Taller legs leave room for the tail of the shared fighter hull at
        // the nose-up attitudes used on landing.
        let leg = (1.35 + 0.22 * gross.max(1.0).log10() - 0.2).max(belly + 0.75) + 0.85;
        // The track stays wide enough, relative to the height of the centre of
        // mass, that small aircraft do not tip onto a wing while braking.
        let track = (0.24 * self.span).clamp(1.4, 9.0).max(0.85 * leg);
        let nose_ahead = (0.30 * self.span).clamp(3.2, 9.0);
        let main_behind = if self.role == Role::Bomber {
            0.6
        } else {
            (0.05 * self.span).clamp(0.6, 2.2)
        };
        let stroke = (0.30 + 0.035 * gross.max(1.0).log10()).clamp(0.32, 0.62);
        let nose = strut(
            DVec3::new(nose_ahead, 0.0, leg),
            gross * NOSE_SHARE,
            omega,
            stroke,
            false,
        );
        let main = |side: f64| {
            strut(
                DVec3::new(-main_behind, side * track * 0.5, leg),
                gross * (1.0 - NOSE_SHARE) * 0.5,
                omega,
                stroke,
                true,
            )
        };
        LandingGear::with_struts([nose, main(-1.0), main(1.0)], extended)
    }

    /// Whether the aircraft keeps attitude control with thrusters in thin air.
    pub fn reaches_space(&self) -> bool {
        self.role == Role::Experimental || self.max_mach >= 5.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hangar_lists_all_34_aircraft_once() {
        assert_eq!(FLEET.len(), 34);
        for (i, a) in FLEET.iter().enumerate() {
            assert!(FLEET[..i].iter().all(|b| b.name != a.name), "{}", a.name);
            assert!(!a.persian.is_empty() && !a.country.is_empty() && !a.engines.is_empty());
            assert!(a.max_mach > 0.5 && a.ceiling > 5_000.0 && a.mass > 500.0);
        }
        let dedicated: Vec<_> = FLEET
            .iter()
            .filter(|a| a.status == ModelStatus::Dedicated)
            .collect();
        assert_eq!(dedicated.len(), 34);
        let mut models: Vec<_> = dedicated.iter().filter_map(|a| a.model).collect();
        models.sort_unstable();
        models.dedup();
        assert_eq!(models.len(), 34, "no dedicated model is shared");
        assert_eq!(ModelStatus::Queued.badge(), "در صف مدل‌سازی اختصاصی");
    }

    #[test]
    fn every_aircraft_has_its_own_flight_profile() {
        for (i, a) in FLEET.iter().enumerate() {
            for b in &FLEET[i + 1..] {
                let same = a.mass == b.mass
                    && a.thrust == b.thrust
                    && a.roll_rate == b.roll_rate
                    && a.fuel == b.fuel;
                assert!(!same, "{} and {} fly alike", a.name, b.name);
            }
        }
        let bomber = FLEET[9].airframe();
        let light = FLEET[6].airframe();
        assert!(bomber.empty_mass > 5.0 * light.empty_mass);
        assert!(bomber.max_roll_rate < light.max_roll_rate);
        assert!(FLEET[X99].airframe().wave_drag < 0.2 * Airframe::MULTIROLE.wave_drag);
    }

    #[test]
    fn every_aircraft_survives_runway_spawn_and_warp_flight() {
        use crate::{JetStatus, PlayerInput, World, iran, terrain};
        use flight_model::ControlInputs;
        let dt = 1.0 / 120.0;
        assert_eq!(terrain::noise(f64::INFINITY, f64::NAN), 0.0);
        for (i, a) in FLEET.iter().enumerate() {
            let mut runway = World::free(Craft::Fighter, &iran::AIRPORTS[0], 7);
            runway.fit_aircraft(i);
            let idle = PlayerInput {
                controls: ControlInputs {
                    gear: 1.0,
                    brakes: 1.0,
                    ..ControlInputs::default()
                },
                ..PlayerInput::default()
            };
            for _ in 0..120 {
                runway.step(&idle, dt);
                assert_eq!(
                    runway.player().status,
                    JetStatus::Alive,
                    "runway {}",
                    a.name
                );
            }

            let mut air = World::free_airborne(Craft::Fighter, &iran::AIRPORTS[0], 7);
            air.fit_aircraft(i);
            let mut fly = PlayerInput {
                controls: ControlInputs {
                    throttle: 0.8,
                    ..ControlInputs::default()
                },
                ..PlayerInput::default()
            };
            for step in 0..600 {
                fly.warp = step == 120 || step == 360;
                air.step(&fly, dt);
                let p = air.player();
                assert_eq!(p.status, JetStatus::Alive, "air {} step {step}", a.name);
                assert!(p.state().position.is_finite(), "pos {}", a.name);
                assert!(p.state().velocity.is_finite(), "vel {}", a.name);
            }
        }
    }
}
