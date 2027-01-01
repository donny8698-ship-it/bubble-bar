//! What the Chinese almanac calls good and bad on a day. The lists come from a file loaded from the internet; only the words for them are here.

/// The almanac's own names for what is done on a day, in our words, the most useful first.
const WORDS: &str = "zhuShi=Everything|yuShi=Nothing else|jiaQu=Weddings|chuXing=Travel|yiXi=Moving home|ruZhai=Moving into a new home|kaiShi=Opening a business|liQuanJiaoYi=Contracts and trading|liQuan=Signing contracts|jiaoYi=Trading|naChai=Collecting money|qiuCai=Seeking money|maiChe=Buying a car|zhiChan=Buying property|guYong=Hiring|fuRen=Starting a new job|ruXue=Starting school|xiYi=Learning a skill|DingHun=Engagements|dingMeng=Engagements|naCai=Betrothal gifts|qiuYi=Seeing a doctor|qiuYiLiaoBing=Seeing a doctor|zhiBing=Medical treatment|zhenJiu=Acupuncture|tanBing=Visiting the sick|liFa=Haircuts|TiTou=Shaving the head|zhengShou=Cutting nails|huiQinYou=Meeting family and friends|huiYou=Meeting friends|jianGui=Meeting important people|qiFu=Praying for blessings|jiSi=Honouring ancestors|xiuZao=Renovation|dongTu=Breaking ground|qiJiDongTu=Breaking ground|anChuang=Placing a bed|saoShe=Cleaning the house|qiuSi=Praying for children|kaiGuang=Blessing a statue|zhaiJiao=Temple rites|qiJiao=Temple rites|chouShen=Thanking the gods|anXiang=Setting up an altar|fenXiang=Burning incense|siZhao=Honouring the kitchen god|puDu=Rites for lost souls|muYu=Bathing|guanJi=Coming-of-age rites|wenMing=Asking for a match|naXu=Welcoming a son-in-law|guiNing=Visiting the bride's parents|heZhang=Hanging bed curtains|jinRenKou=Taking in a family member|fenJu=Living apart|caiYi=Making clothes|wanMian=Bridal face care|kaiRong=Bridal face care|anMen=Fitting doors|xiuMen=Repairing doors|zuoZhao=Building a stove|gaiWu=Building a roof|gaiWuHeJi=Building a roof|heJi=Closing the roof|zaoWu=Building a house|qiJi=Laying foundations|shuZhu=Raising pillars|shangLiang=Raising the roof beam|zuoLiang=Making beams|faMuZuoLiang=Making beams|kaiZhuYan=Making pillars|chuanPing=Fitting a frame|dingSang=Setting stones|xiuShi=Decorating walls|jiaMa=Setting up a workbench|chaiXie=Taking down a house|poWu=Taking down a house|poWuHuaiYuan=Taking down a house|huaiYuan=Taking down walls|buYuan=Mending walls|pingZhi=Mending roads|zaoQiao=Building a bridge|zhuDi=Building a dam|kaiCe=Building a toilet|zuoCe=Building a toilet|zaoCang=Building a storehouse|zaoCangKu=Building a storehouse|kaiCang=Opening a storehouse|chuHuoCai=Sending out goods|guaBian=Hanging a shop sign|anJi=Installing machines|anJiXie=Installing machines|zaoCheQi=Building vehicles|zaoChuan=Building a boat|chengChuan=Boat trips|duShui=Crossing water|jieChu=Clearing bad luck|xieTu=Thanking the earth|chuHuo=Moving the house altar|diaoKe=Carving|suHui=Making statues|zaoMiao=Building a temple|jueJing=Digging a well|kaiJing=Digging a well or pond|kaiChi=Digging a pond|kaiQu=Digging a canal|fangShui=Draining water|zuoBei=Building a reservoir|zaiZhong=Planting|faMu=Cutting trees|naChu=Buying livestock|zaoChuChou=Building animal pens|muYang=Grazing animals|jiaoNiuMa=Training animals|buZhuo=Pest control|tianLie=Hunting|quYu=Fishing|jieWang=Making nets|geMi=Collecting honey|saiXue=Blocking burrows|duanYi=Stopping ants|jingLuo=Weaving|yunNiang=Brewing|zuoRan=Dyeing|guZhu=Metal casting|anDuiWei=Setting a millstone|guiXiu=Placing a roof ridge|ciSong=Lawsuits|xingSang=Funerals|anZang=Burials|poTu=Breaking ground for a grave|ruLian=Placing in a coffin|yiJiu=Moving a coffin|chengFu=Putting on mourning clothes|chuFu=Ending mourning|xiuFen=Repairing a grave|qiZuan=Moving a grave|liBei=Setting a gravestone|kaiShengFen=Preparing a grave|heShouMu=Making a coffin";

type Block = (u8, Vec<u8>, Vec<u8>, Vec<u8>);
pub struct Almanac { names: Vec<String>, blocks: Vec<Block> }

/// Takes the two tables out of the file, as plain text to keep. Nothing in it is run.
pub fn extract(js: &str) -> Option<String> {
    let names = js.split_once("YI_JI:[").filter(|x| !x.0.ends_with("DAY_"))?.1.split_once(']')?.0;
    let names: Vec<&str> = names.split('\'').skip(1).step_by(2).map(|n| n.trim_matches(['{', '}']).rsplit('.').next().unwrap_or("")).collect();
    let days = js.split_once("DAY_YI_JI:'")?.1.split_once('\'')?.0;
    let s = format!("{}\n{days}", names.join(" "));
    Almanac::load(&s).map(|_| s)
}
fn bytes(s: &str) -> Option<Vec<u8>> { s.len().is_multiple_of(2).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect())? }

impl Almanac {
    pub fn load(s: &str) -> Option<Self> {
        let (names, days) = s.split_once('\n')?;
        let names: Vec<String> = names.split(' ').map(String::from).collect();
        // each part ends with the two figures of the next one's day
        let parts: Vec<&str> = days.trim().split('=').collect();
        let mut blocks = vec![];
        for w in parts.windows(2) {
            let day = w[0].get(w[0].len().checked_sub(2)?..)?;
            let last = std::ptr::eq(w[1], *parts.last()?);
            let body = if last { w[1] } else { w[1].get(..w[1].len().checked_sub(2)?)? };
            let (months, lists) = body.split_once(':')?;
            let (good, bad) = lists.split_once(',')?;
            blocks.push((bytes(day)?[0], bytes(months)?, bytes(good)?, bytes(bad)?));
        }
        // whole, or not at all: every day of every month has to be there
        let whole = names.len() >= 140 && blocks.len() > 500 && blocks.iter().all(|b| b.0 < 60 && b.1.iter().all(|m| *m < 60) && b.2.iter().chain(&b.3).all(|n| (*n as usize) < names.len()));
        whole.then_some(Self { names, blocks })
    }
    /// Good and bad on a day, by its places in the round of sixty.
    pub fn day(&self, month: usize, day: usize) -> Option<(Vec<&'static str>, Vec<&'static str>)> {
        let b = self.blocks.iter().find(|b| b.0 as usize == day && b.1.contains(&(month as u8)))?;
        let words = |v: &[u8]| {
            let mut w: Vec<(usize, &str)> = v.iter().filter_map(|n| { let k = &self.names[*n as usize]; WORDS.split('|').enumerate().find_map(|(i, w)| w.split_once('=').filter(|w| w.0 == k).map(|w| (i, w.1))) }).collect();
            w.sort();
            let mut out: Vec<&str> = vec![];
            for (_, w) in w { if !out.contains(&w) { out.push(w) } }
            out
        };
        Some((words(&b.2), words(&b.3)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A small made-up table in the same form: every day has one list for all months.
    fn sample() -> String {
        let keys: Vec<&str> = WORDS.split('|').map(|w| w.split_once('=').unwrap().0).collect();
        let months: String = (0..60).map(|m| format!("{m:02X}")).collect();
        let days: String = (0..540).map(|d| format!("{:02X}={months}:0302,{:02X}", d % 60, d % 60)).collect();
        format!("x DAY_YI_JI:'{days}', YI_JI:[{}] y", keys.iter().map(|k| format!("'{{yj.{k}}}'")).collect::<Vec<_>>().join(","))
    }
    #[test]
    fn reads_the_table() {
        let js = sample().replace("YI_JI:[", "ZZ YI_JI:[");
        let a = Almanac::load(&extract(&js).unwrap()).unwrap();
        assert_eq!(a.day(36, 2).unwrap(), (vec!["Weddings", "Travel"], vec!["Weddings"]));
        assert_eq!(a.day(0, 59).unwrap().0.len(), 2);
    }
    #[test]
    fn broken_files_are_refused() {
        let s = extract(&sample()).unwrap();
        for t in ["", "a\nb", "<html>", &s[..s.len() / 2], &s.replace(':', ""), &s.replace("=00", "=ZZ"), &s.replace("0302", "FF02")] { assert!(Almanac::load(t).is_none()) }
        for t in ["", "YI_JI:['a']", "DAY_YI_JI:'00=00:00,00'"] { assert!(extract(t).is_none()) }
    }
    #[test]
    fn each_word_is_there_once() {
        let k: Vec<&str> = WORDS.split('|').map(|w| w.split_once('=').unwrap().0).collect();
        let mut u = k.clone(); u.sort(); u.dedup();
        assert_eq!((u.len(), k.len()), (141, 141));
    }
}
