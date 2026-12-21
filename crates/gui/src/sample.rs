//! A generated sample document for testing the editor: French text with accents, headings, lists,
//! checklists and quotes. The sentences are our own.

use feuillet_core::{BlockKind, Document, Mark, NewBlock, Span};

const SENTENCES: &[&str] = &[
    "Le vent d'été traverse la vigne et sèche les feuilles après l'orage.",
    "À midi, la conductance stomatique chute nettement sur les parcelles non irriguées.",
    "On a relevé la température du sol à trois profondeurs, chaque matin à sept heures.",
    "Ça ressemble à une évidence, mais les mesures de juillet racontent autre chose.",
    "Les élèves ont noté leurs observations dans un cahier, sans rien effacer.",
    "Où ranger les échantillons quand la chambre froide est pleine ?",
    "Écrire simplement, c'est déjà beaucoup : une idée par paragraphe, pas davantage.",
    "La pluie de la nuit a rempli les gouttières, et le chemin est redevenu boueux.",
    "Chaque parcelle reçoit un numéro, une couleur et une fiche d'entretien.",
    "Il faudra reprendre le modèle avec les données corrigées avant la réunion de lundi.",
    "Les rendements varient peu d'une année à l'autre, sauf après un printemps très sec.",
    "Noël approche ; le laboratoire fermera deux semaines, du vingt-trois au six janvier.",
];

const HEADINGS: &[&str] = &[
    "Introduction",
    "Matériel et méthodes",
    "Résultats",
    "Discussion",
    "Annexes",
    "Notes de terrain",
];

const ITEMS: &[&str] = &[
    "Relever les sondes",
    "Vérifier l'étalonnage",
    "Envoyer les données à l'équipe",
    "Préparer les étiquettes",
];

/// A small deterministic generator, so the sample is the same on every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

pub fn document(blocks: usize) -> Document {
    let mut rng = Lcg(42);
    let mut out: Vec<NewBlock> = Vec::with_capacity(blocks);
    out.push(NewBlock::new(
        BlockKind::Heading(1),
        "Document d'essai de Feuillet",
    ));
    out.extend(showcase());
    let mut section = 0;
    while out.len() < blocks {
        let i = out.len();
        if i % 24 == 1 {
            push(
                &mut out,
                (
                    BlockKind::Heading(2),
                    format!("{}. {}", section + 1, HEADINGS[section % HEADINGS.len()]),
                ),
            );
            section += 1;
            continue;
        }
        match rng.next(10) {
            0 => {
                let ordered = rng.next(2) == 0;
                for _ in 0..3 {
                    let text = SENTENCES[rng.next(SENTENCES.len())].to_owned();
                    push(
                        &mut out,
                        (
                            BlockKind::ListItem {
                                ordered,
                                checked: None,
                            },
                            text,
                        ),
                    );
                }
            }
            1 => {
                for _ in 0..2 {
                    let checked = Some(rng.next(2) == 0);
                    let text = ITEMS[rng.next(ITEMS.len())].to_owned();
                    push(
                        &mut out,
                        (
                            BlockKind::ListItem {
                                ordered: false,
                                checked,
                            },
                            text,
                        ),
                    );
                }
            }
            2 => push(
                &mut out,
                (
                    BlockKind::Quote,
                    SENTENCES[rng.next(SENTENCES.len())].to_owned(),
                ),
            ),
            3 if i.is_multiple_of(7) => {
                push(&mut out, (BlockKind::Heading(3), "Remarques".to_owned()))
            }
            _ => {
                let n = 1 + rng.next(4);
                let text: Vec<&str> = (0..n)
                    .map(|_| SENTENCES[rng.next(SENTENCES.len())])
                    .collect();
                push(&mut out, (BlockKind::Paragraph, text.join(" ")));
            }
        }
    }
    out.truncate(blocks.max(1));
    Document::from_blocks(out)
}

fn push(out: &mut Vec<NewBlock>, block: (BlockKind, String)) {
    out.push(block.into());
}

/// A short section near the top with every kind of block and mark, to look at the rendering.
fn showcase() -> Vec<NewBlock> {
    let item = |ordered| BlockKind::ListItem {
        ordered,
        checked: None,
    };
    let marked = "Le gras, l'italique, le souligné, le barré, le code, le surlignage et un lien.";
    let at = |word: &str| {
        let start = marked.find(word).map_or(0, |b| marked[..b].chars().count());
        (start, start + word.chars().count())
    };
    let span = |word: &str, mark: Mark| {
        let (a, b) = at(word);
        Span::new(a, b, mark)
    };
    vec![
        NewBlock::new(BlockKind::Paragraph, marked).spans(vec![
            span("gras", Mark::Bold),
            span("italique", Mark::Italic),
            span("souligné", Mark::Underline),
            span("barré", Mark::Strike),
            span("code", Mark::Code),
            span("surlignage", Mark::Highlight),
            span("un lien", Mark::Link("https://example.org".to_owned())),
        ]),
        NewBlock::new(item(false), "Une liste à puces"),
        NewBlock::new(item(false), "avec un niveau imbriqué").indent(1),
        NewBlock::new(item(true), "et une sous-liste numérotée").indent(2),
        NewBlock::new(item(true), "deuxième point").indent(2),
        NewBlock::new(item(false), "de retour au premier niveau"),
        NewBlock::new(BlockKind::Divider, ""),
        NewBlock::new(
            BlockKind::Raw,
            "| Parcelle | Rendement |\n|----------|-----------|\n| A        | 42 hl/ha  |",
        ),
    ]
}
