use crate::aws_files::AwsFiles;
use crate::credentials::Profile;
use crate::errors::{AwsumeError, Result};
use std::collections::HashMap;

pub struct ProfileManager {
    aws_files: AwsFiles,
}

impl ProfileManager {
    pub fn new() -> Result<Self> {
        Ok(Self {
            aws_files: AwsFiles::new()?,
        })
    }

    pub fn load_profiles(&self) -> Result<HashMap<String, Profile>> {
        self.aws_files.load_profiles()
    }

    pub fn get_profile(&self, name: &str) -> Result<Profile> {
        self.aws_files.get_profile(name)
    }

    pub fn find_profile(&self, search: &str, fuzzy: bool) -> Result<Profile> {
        let profiles = self.load_profiles()?;

        // Exact match
        if let Some(profile) = profiles.get(search) {
            return Ok(profile.clone());
        }

        if fuzzy {
            // Try prefix match
            let prefix_matches: Vec<_> = profiles
                .iter()
                .filter(|(name, _)| name.starts_with(search))
                .collect();

            if prefix_matches.len() == 1 {
                return Ok(prefix_matches[0].1.clone());
            }

            // Try contains match
            let contains_matches: Vec<_> = profiles
                .iter()
                .filter(|(name, _)| name.contains(search))
                .collect();

            if contains_matches.len() == 1 {
                return Ok(contains_matches[0].1.clone());
            }

            // Try Levenshtein distance
            let mut closest: Option<(&String, &Profile, usize)> = None;
            for (name, profile) in &profiles {
                let distance = strsim::levenshtein(search, name);
                if distance <= 3 {
                    // Maximum distance threshold
                    if let Some((_, _, min_dist)) = closest {
                        if distance < min_dist {
                            closest = Some((name, profile, distance));
                        }
                    } else {
                        closest = Some((name, profile, distance));
                    }
                }
            }

            if let Some((_, profile, _)) = closest {
                return Ok(profile.clone());
            }
        }

        Err(AwsumeError::ProfileNotFound(search.to_string()))
    }

    pub fn list_profiles(&self) -> Result<Vec<Profile>> {
        let profiles = self.load_profiles()?;
        let mut profile_list: Vec<Profile> = profiles.into_values().collect();
        profile_list.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(profile_list)
    }

    pub fn list_profile_names(&self) -> Result<Vec<String>> {
        self.aws_files.list_profile_names()
    }

    pub fn resolve_profile_chain(&self, profile_name: &str) -> Result<Vec<Profile>> {
        let mut chain = Vec::new();
        let mut current_name = profile_name.to_string();
        let mut visited = std::collections::HashSet::new();

        loop {
            if visited.contains(&current_name) {
                return Err(AwsumeError::InvalidProfile(format!(
                    "Circular dependency detected in profile chain: {}",
                    profile_name
                )));
            }

            visited.insert(current_name.clone());

            let profile = self.get_profile(&current_name)?;
            chain.push(profile.clone());

            if let Some(source) = &profile.source_profile {
                current_name = source.clone();
            } else {
                break;
            }
        }

        // Reverse to get source -> target order
        chain.reverse();
        Ok(chain)
    }

    pub fn format_profile_list(&self, profiles: &[Profile], show_details: bool) -> String {
        let mut output = String::new();

        for profile in profiles {
            output.push_str(&format!("  {}", profile.name));

            if show_details {
                if let Some(role_arn) = &profile.role_arn {
                    output.push_str(&format!("\n    Role ARN: {}", role_arn));
                }
                if let Some(source) = &profile.source_profile {
                    output.push_str(&format!("\n    Source Profile: {}", source));
                }
                if let Some(mfa) = &profile.mfa_serial {
                    output.push_str(&format!("\n    MFA Serial: {}", mfa));
                }
                if let Some(region) = &profile.region {
                    output.push_str(&format!("\n    Region: {}", region));
                }
            }

            output.push('\n');
        }

        output
    }

    pub fn parse_arn(arn: &str) -> Result<ArnComponents> {
        let parts: Vec<&str> = arn.split(':').collect();

        if parts.len() < 6 || parts[0] != "arn" {
            return Err(AwsumeError::Parse(format!("Invalid ARN format: {}", arn)));
        }

        Ok(ArnComponents {
            partition: parts[1].to_string(),
            service: parts[2].to_string(),
            region: parts[3].to_string(),
            account_id: parts[4].to_string(),
            resource: parts[5..].join(":"),
        })
    }
}

impl Default for ProfileManager {
    fn default() -> Self {
        Self::new().expect("Failed to initialize ProfileManager")
    }
}

#[derive(Debug, Clone)]
pub struct ArnComponents {
    pub partition: String,
    pub service: String,
    pub region: String,
    pub account_id: String,
    pub resource: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arn_parsing() {
        let arn = "arn:aws:iam::123456789012:role/MyRole";
        let components = ProfileManager::parse_arn(arn).unwrap();

        assert_eq!(components.partition, "aws");
        assert_eq!(components.service, "iam");
        assert_eq!(components.region, "");
        assert_eq!(components.account_id, "123456789012");
        assert_eq!(components.resource, "role/MyRole");
    }

    #[test]
    fn test_fuzzy_matching() {
        // This would need actual profiles to test properly
        let manager = ProfileManager::new();
        assert!(manager.is_ok());
    }
}
