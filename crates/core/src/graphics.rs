//! Graphics cards of this computer, for the settings that tell Umbriel to ignore some.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Where distributions keep the names of PCI devices.
const PCI_IDS: [&str; 2] = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    /// `domain:bus:slot.function`. Missing for cards that are not on a PCI bus.
    pub address: Option<String>,
    /// Maker and product, where known.
    pub name: Option<String>,
    /// The path to save. Missing for cards without a display driver.
    pub path: Option<String>,
    /// Every path that leads to this card now, including those that change after a restart.
    pub paths: BTreeSet<String>,
    /// Has connectors for monitors.
    pub has_outputs: bool,
}

impl Card {
    pub fn has_path(&self, path: &str) -> bool {
        self.paths.contains(path)
    }

    /// Umbriel does not care about the case either.
    pub fn has_address(&self, address: &str) -> bool {
        let own = self.address.as_deref();
        own.is_some_and(|own| own.eq_ignore_ascii_case(address))
    }
}

/// Whether cards that could show a picture exist, but every one of them is ignored.
pub fn all_ignored(cards: &[Card], paths: &[&str], addresses: &[&str]) -> bool {
    let mut usable = cards.iter().filter(|card| card.has_outputs).peekable();
    usable.peek().is_some()
        && usable.all(|card| {
            paths.iter().any(|path| card.has_path(path))
                || addresses.iter().any(|address| card.has_address(address))
        })
}

pub fn connected() -> Vec<Card> {
    let ids = PCI_IDS.map(PathBuf::from);
    read_from(Path::new("/sys"), Path::new("/dev"), &ids)
}

/// Whatever cannot be read is left out.
fn read_from(sys: &Path, dev: &Path, ids: &[PathBuf]) -> Vec<Card> {
    let pci = sys.join("bus/pci/devices");
    // Each card with its physical device, which tells apart those without an address.
    let mut cards: Vec<(PathBuf, Card)> = Vec::new();
    for (address, path) in entries(&pci) {
        if is_address(&address) && read(&path.join("class")).starts_with("0x03") {
            let address = Some(address);
            let card = Card {
                address,
                ..Card::default()
            };
            cards.push((fs::canonicalize(&path).unwrap_or(path), card));
        }
    }

    let dri = dev.join("dri");
    let links = links(&[dri.join("by-path"), dri.clone(), dev.to_owned()]);
    for (node, path) in entries(&sys.join("class/drm")) {
        // The others are connectors, such as `card1-DP-1`.
        if !is_numbered(&node, "card") && !is_numbered(&node, "renderD") {
            continue;
        }
        let Ok(real) = fs::canonicalize(&path) else {
            continue;
        };
        let device = real
            .ancestors()
            .skip(1)
            .find(|parent| parent.file_name().is_some_and(|name| name != "drm"))
            .unwrap_or(&real);
        // As in Umbriel, the nearest PCI device above the card counts as the card.
        let address = device
            .ancestors()
            .filter_map(|parent| parent.file_name()?.to_str())
            .find(|name| is_address(name));
        let place = cards.iter().position(|(other, card)| match address {
            Some(address) => card.has_address(address),
            None => other == device,
        });
        let place = place.unwrap_or_else(|| {
            let address = address.map(str::to_owned);
            let card = Card {
                address,
                ..Card::default()
            };
            cards.push((device.to_owned(), card));
            cards.len() - 1
        });
        let card = &mut cards[place].1;
        card.has_outputs |= entries(&real).iter().any(|(name, _)| {
            let connector = name.strip_prefix(&node).and_then(|n| n.strip_prefix('-'));
            // Writeback connectors record the picture instead of showing it.
            connector.is_some_and(|connector| !connector.starts_with("Writeback"))
        });
        let node = dri.join(node);
        let target = fs::canonicalize(&node).ok();
        let same = links.iter().filter(|(_, to)| Some(to) == target.as_ref());
        card.paths.extend(same.filter_map(|(link, _)| text(link)));
        card.paths.extend(text(&node));
    }

    let ids = ids.iter().find_map(|file| fs::read(file).ok());
    let ids = String::from_utf8_lossy(ids.as_deref().unwrap_or_default());
    let by_path = text(&dri.join("by-path")).unwrap_or_default();
    let mut cards: Vec<Card> = cards
        .into_iter()
        .map(|(device, mut card)| {
            card.path = stable_path(&card.paths, &by_path);
            let id = |file| read(&device.join(file)).trim_start_matches("0x").to_owned();
            // A device that only sits below a PCI device must not take its name.
            let is_pci = device.file_name().and_then(|name| name.to_str());
            if is_pci.is_some_and(is_address) {
                card.name = product_name(&ids, &id("vendor"), &id("device"));
            }
            card
        })
        .collect();
    cards.sort_by(|a, b| {
        let key = |card: &Card| (card.address.is_none(), card.address.clone());
        key(a).cmp(&key(b)).then_with(|| a.path.cmp(&b.path))
    });
    cards
}

/// Links in `by-path` survive a restart, unlike numbers. The card itself comes before its render
/// node, and its PCI link before others.
fn stable_path(paths: &BTreeSet<String>, by_path: &str) -> Option<String> {
    let rank = |path: &&String| {
        let link = Path::new(path).strip_prefix(by_path).ok();
        let link = link.and_then(Path::to_str);
        let name = path.rsplit('/').next().unwrap_or_default();
        let is_card = link.map_or(is_numbered(name, "card"), |link| link.ends_with("-card"));
        let is_render = link.map_or(is_numbered(name, "renderD"), |link| {
            link.ends_with("-render")
        });
        (
            !is_card,
            !is_render,
            link.is_none(),
            !link.is_some_and(|link| link.starts_with("pci-")),
        )
    };
    paths.iter().min_by_key(rank).cloned()
}

/// Name and path of everything in a folder, in a fixed order.
fn entries(folder: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut entries: Vec<_> = entries
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .collect();
    entries.sort();
    entries
}

/// Links in these folders and where they lead.
fn links(folders: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    let all = folders.iter().flat_map(|folder| entries(folder));
    all.filter(|(_, path)| path.is_symlink())
        .filter_map(|(_, path)| Some((path.clone(), fs::canonicalize(path).ok()?)))
        .collect()
}

fn read(file: &Path) -> String {
    let text = fs::read_to_string(file).unwrap_or_default();
    text.trim().to_owned()
}

fn text(path: &Path) -> Option<String> {
    path.to_str().map(str::to_owned)
}

fn is_numbered(name: &str, prefix: &str) -> bool {
    let number = name.strip_prefix(prefix).unwrap_or_default();
    !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
}

fn is_address(name: &str) -> bool {
    name.len() == 12
        && name.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b':',
            10 => b == b'.',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Looks a device up in the text of `pci.ids`. A product that is not listed leaves the maker.
fn product_name(ids: &str, vendor: &str, device: &str) -> Option<String> {
    let entry = |line: &str, id: &str| {
        let (found, name) = line.split_once("  ")?;
        (!id.is_empty() && found.eq_ignore_ascii_case(id)).then(|| name.trim().to_owned())
    };
    let mut lines = ids.lines();
    let maker = lines.find_map(|line| entry(line, vendor))?;
    let product = lines
        .take_while(|line| line.starts_with(['\t', '#']) || line.is_empty())
        .find_map(|line| entry(line.strip_prefix('\t')?, device));
    // "AD106 [GeForce RTX 4060 Ti]" and "Advanced Micro Devices, Inc. [AMD/ATI]": people know
    // the part in brackets.
    let known_as = |name: String| {
        let inner = name
            .strip_suffix(']')
            .and_then(|name| name.rsplit_once('['));
        let inner = inner.map(|(_, inner)| inner.trim().to_owned());
        inner.filter(|inner| !inner.is_empty()).unwrap_or(name)
    };
    let maker = known_as(maker);
    Some(match product {
        Some(product) => format!("{maker} {}", known_as(product)),
        None => maker,
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    const IDS: &str = "# comment\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\
        \t744c  Navi 31 [Radeon RX 7900 XTX]\n\t\t1002 2803  Not a device\n\
        10de  NVIDIA Corporation\n# comment\n\t2803  AD106 [GeForce RTX 4060 Ti]\n\
        8086  Intel Corporation\n\t1912  HD Graphics 530\n";

    /// A made-up `/sys` and `/dev`.
    struct Computer(tempfile::TempDir);

    impl Computer {
        fn new() -> Self {
            let computer = Self(tempfile::tempdir().unwrap());
            for folder in [
                "sys/bus/pci/devices",
                "sys/class/drm",
                "sys/devices",
                "dev/dri/by-path",
            ] {
                fs::create_dir_all(computer.at(folder)).unwrap();
            }
            fs::write(computer.at("pci.ids"), IDS).unwrap();
            computer
        }

        fn at(&self, path: &str) -> PathBuf {
            self.0.path().join(path)
        }

        fn dev(&self, path: &str) -> String {
            text(&self.at("dev/dri").join(path)).unwrap()
        }

        fn pci(&self, address: &str, class: &str, vendor: &str, device: &str) {
            let folder = self.at(&format!("sys/devices/pci0000:00/{address}"));
            fs::create_dir_all(&folder).unwrap();
            for (file, value) in [("class", class), ("vendor", vendor), ("device", device)] {
                fs::write(folder.join(file), format!("0x{value}\n")).unwrap();
            }
            symlink(&folder, self.at(&format!("sys/bus/pci/devices/{address}"))).unwrap();
        }

        /// A node of a display driver, below a folder of `sys/devices`.
        fn node(&self, device: &str, node: &str, connectors: &[&str], link: Option<&str>) {
            let folder = self.at(&format!("sys/devices/{device}/drm/{node}"));
            fs::create_dir_all(&folder).unwrap();
            for connector in connectors {
                fs::create_dir(folder.join(format!("{node}-{connector}"))).unwrap();
            }
            symlink(&folder, self.at(&format!("sys/class/drm/{node}"))).unwrap();
            fs::write(self.dev(node), "").unwrap();
            if let Some(link) = link {
                symlink(format!("../{node}"), self.dev(&format!("by-path/{link}"))).unwrap();
            }
        }

        fn cards(&self) -> Vec<Card> {
            let ids = [self.at("missing.ids"), self.at("pci.ids")];
            read_from(&self.at("sys"), &self.at("dev"), &ids)
        }
    }

    const NVIDIA: &str = "0000:03:00.0";
    const AMD: &str = "0000:0a:00.0";

    /// One card with a driver, one reserved for virtual machines, and a sound card.
    fn two_cards() -> Computer {
        let computer = Computer::new();
        computer.pci(AMD, "030000", "1002", "744c");
        computer.pci(NVIDIA, "030200", "10de", "2803");
        computer.pci("0000:0a:00.1", "040300", "1002", "ab30");
        let device = format!("pci0000:00/{AMD}");
        computer.node(
            &device,
            "card1",
            &["DP-1", "Writeback-1"],
            Some("pci-0000:0a:00.0-card"),
        );
        computer.node(&device, "renderD128", &[], Some("pci-0000:0a:00.0-render"));
        computer
    }

    #[test]
    fn look06_cards_have_product_names_and_addresses() {
        let cards = two_cards().cards();
        let shown: Vec<_> = cards
            .iter()
            .map(|card| (card.address.as_deref(), card.name.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                (Some(NVIDIA), Some("NVIDIA Corporation GeForce RTX 4060 Ti")),
                (Some(AMD), Some("AMD/ATI Radeon RX 7900 XTX")),
            ]
        );
    }

    #[test]
    fn look06_names_may_be_missing() {
        let computer = two_cards();
        computer.pci("0000:0b:00.0", "030000", "8086", "ffff");
        computer.pci("0000:0c:00.0", "030000", "8086", "1912");
        computer.pci("0000:0d:00.0", "030000", "abcd", "1912");
        let names: Vec<_> = computer.cards().into_iter().map(|c| c.name).collect();
        assert_eq!(names[2].as_deref(), Some("Intel Corporation"));
        assert_eq!(
            names[3].as_deref(),
            Some("Intel Corporation HD Graphics 530")
        );
        assert_eq!(names[4], None);

        fs::remove_file(computer.at("pci.ids")).unwrap();
        let cards = computer.cards();
        assert_eq!(cards.len(), 5);
        assert!(cards.iter().all(|card| card.name.is_none()));
    }

    #[test]
    fn look06_the_path_survives_a_restart() {
        let computer = two_cards();
        let cards = computer.cards();
        let link = computer.dev("by-path/pci-0000:0a:00.0-card");
        assert_eq!(cards[1].path.as_deref(), Some(link.as_str()));

        // Without the link, the number is all there is.
        fs::remove_file(&link).unwrap();
        let path = computer.cards()[1].path.clone();
        assert_eq!(path, Some(computer.dev("card1")));
    }

    #[test]
    fn look06_a_card_without_a_driver_has_only_an_address() {
        let cards = two_cards().cards();
        assert_eq!(cards[0].path, None);
        assert!(cards[0].has_address(NVIDIA));
    }

    #[test]
    fn look06_a_card_is_known_by_all_its_paths() {
        let computer = two_cards();
        symlink("card1", computer.dev("my-card")).unwrap();
        let card = &computer.cards()[1];
        for path in [
            "card1",
            "renderD128",
            "my-card",
            "by-path/pci-0000:0a:00.0-card",
            "by-path/pci-0000:0a:00.0-render",
        ] {
            assert!(card.has_path(&computer.dev(path)), "{path}");
        }
        assert!(!card.has_path(&computer.dev("card0")));
        assert!(card.has_address("0000:0A:00.0"));
    }

    #[test]
    fn look06_cards_outside_pci_are_found() {
        let computer = two_cards();
        computer.node(
            "platform/gpu",
            "card2",
            &["HDMI-A-1"],
            Some("platform-gpu-card"),
        );
        let cards = computer.cards();
        assert_eq!(cards.len(), 3);
        assert_eq!((&cards[2].address, &cards[2].name), (&None, &None));
        let link = computer.dev("by-path/platform-gpu-card");
        assert_eq!(cards[2].path.as_deref(), Some(link.as_str()));
    }

    #[test]
    fn look06_nothing_to_read_gives_no_cards() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(read_from(temp.path(), temp.path(), &[]), []);
        assert!(!all_ignored(&[], &["/dev/dri/card1"], &[AMD]));
    }

    #[test]
    fn look06_all_ignored_counts_only_cards_with_outputs() {
        let computer = two_cards();
        // Has a driver, but nowhere to plug in a monitor.
        computer.pci("0000:0b:00.0", "030200", "10de", "2803");
        computer.node("pci0000:00/0000:0b:00.0", "card2", &["Writeback-1"], None);
        let cards = computer.cards();
        assert!(!all_ignored(&cards, &[], &[]));
        assert!(!all_ignored(&cards, &[], &[NVIDIA, "0000:0b:00.0"]));
        assert!(all_ignored(&cards, &[], &["0000:0A:00.0"]));
        assert!(all_ignored(&cards, &[&computer.dev("renderD128")], &[]));

        // With a second usable card, both have to be ignored, in either list.
        computer.node("platform/gpu", "card3", &["HDMI-A-1"], None);
        let cards = computer.cards();
        assert!(!all_ignored(&cards, &[], &[AMD]));
        assert!(all_ignored(&cards, &[&computer.dev("card3")], &[AMD]));
    }
}
