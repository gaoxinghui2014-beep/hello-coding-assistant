use crate::skill::Skill;
use crate::usage::{SkillState, UsageLedger};

/// How many skills, and how much of each, an injection may carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionBudget {
    /// The most skills selected.
    pub max_skills: usize,
    /// The most characters of each selected skill body.
    pub skill_chars: usize,
}

impl Default for SelectionBudget {
    fn default() -> Self {
        Self {
            max_skills: 2,
            skill_chars: 1_500,
        }
    }
}

const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "into", "are", "was", "were", "have",
    "has", "had", "not", "but", "can", "will", "would", "should", "could", "you", "your", "our",
    "their", "they", "them", "its", "all", "any", "one", "two", "use", "using", "used", "run",
    "running", "make", "made", "just", "also", "then", "than", "when", "what", "which", "while",
    "please", "need", "want", "file", "files", "code", "test", "tests", "error", "errors",
];

/// Lower-case words of `text`, without stop words or very short fragments.
#[must_use]
pub fn tokens(text: &str) -> Vec<String> {
    let mut words: Vec<String> = text
        .split(|character: char| !character.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|word| word.is_ascii() && word.len() >= 3 && !STOP_WORDS.contains(&word.as_str()))
        .collect();
    words.sort();
    words.dedup();
    words
}

/// The skills whose name or description share the most words with `query`.
/// Ties go to the skill that was injected more often, then to its name.
/// Archived skills are never selected.
#[must_use]
pub fn relevant_skills(
    skills: &[Skill],
    usage: &UsageLedger,
    query: &str,
    budget: &SelectionBudget,
) -> Vec<Skill> {
    let wanted = tokens(query);
    let mut scored: Vec<(usize, u64, String, Skill)> = skills
        .iter()
        .filter(|skill| {
            let key = crate::skill::skill_key(&skill.meta.category, &skill.meta.name);
            usage
                .get(&key)
                .is_none_or(|state| state.state != SkillState::Archived)
        })
        .filter_map(|skill| {
            let haystack = tokens(&format!("{} {}", skill.meta.name, skill.meta.description));
            let score = wanted.iter().filter(|word| haystack.contains(word)).count();
            let uses = usage
                .get(&crate::skill::skill_key(
                    &skill.meta.category,
                    &skill.meta.name,
                ))
                .map_or(0, |state| state.use_count);
            (score > 0).then_some((score, uses, skill.meta.name.clone(), skill.clone()))
        })
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then(right.1.cmp(&left.1))
            .then(left.2.cmp(&right.2))
    });
    scored
        .into_iter()
        .take(budget.max_skills)
        .map(|(_, _, _, skill)| skill)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(name: &str, description: &str, category: &str) -> Skill {
        Skill {
            meta: crate::skill::SkillMeta {
                name: name.to_string(),
                category: category.to_string(),
                description: description.to_string(),
                version: "v".to_string(),
            },
            body: String::new(),
        }
    }

    #[test]
    fn the_most_relevant_skills_win_and_ties_go_to_the_often_used() {
        let skills = [
            skill(
                "release-notes",
                "Write release notes from the changelog",
                "docs",
            ),
            skill(
                "fix-flaky-test",
                "Stabilise a flaky test before merging",
                "testing",
            ),
            skill(
                "fix-windows-path",
                "Repair a Windows path with a space",
                "testing",
            ),
            skill("retired", "Fix a flaky test", "old"),
        ];
        let mut usage = UsageLedger::new();
        usage.insert(
            "testing/fix-windows-path".to_string(),
            crate::usage::SkillUsage {
                use_count: 9,
                ..Default::default()
            },
        );
        usage.insert(
            "old/retired".to_string(),
            crate::usage::SkillUsage {
                state: SkillState::Archived,
                ..Default::default()
            },
        );
        let picked = relevant_skills(
            &skills,
            &usage,
            "The flaky test on the windows runner fails again",
            &SelectionBudget::default(),
        );
        let names = picked
            .iter()
            .map(|skill| skill.meta.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["fix-windows-path", "fix-flaky-test"]);
        assert!(
            relevant_skills(
                &skills,
                &usage,
                "unrelated topic",
                &SelectionBudget::default()
            )
            .is_empty()
        );
        assert_eq!(tokens("Fix the FLAKY-test, please"), ["fix", "flaky"]);
    }
}
