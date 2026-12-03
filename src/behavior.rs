//! The day's movement, chosen from recent activity by one ordered set of rules.

use crate::dragon::{DragonDevelopment, RecentActivity};

/// One movement per run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Behavior {
    /// Sleeps low in cool mist, barely moving.
    Slumber,
    /// Roosts in place a little lower, with slow wing breaths.
    Roost,
    /// Hovers proudly and breathes fire.
    FireBreath,
    /// Two fast laps of strong wing bursts and glides.
    Skyrush,
    /// One slow soaring lap; the everyday flight.
    Soar,
}

const SLUMBER_QUIET_DAYS: u32 = 60;
const ROOST_QUIET_DAYS: u32 = 14;
/// Totals whose crossing earns a week of skyrushing.
const SKYRUSH_MILESTONES: [u64; 6] = [1_000, 5_000, 10_000, 25_000, 50_000, 100_000];
/// A busy week is compared with at most this many of the latest complete weeks.
const SKYRUSH_COMPARED_WEEKS: usize = 52;
/// A top tenth means little with fewer complete weeks than this.
const SKYRUSH_MIN_COMPLETE_WEEKS: usize = 10;
/// A busy week is matched or beaten by at most one in this many compared weeks.
const SKYRUSH_WEEK_SHARE_DENOMINATOR: usize = 10;
const DAYS_PER_WEEK: usize = 7;

/// Choose the movement for the day after the observation date. A nightly run judges
/// the day that just ended, and the dragon shows the result all of the next day. The
/// first matching rule wins:
///
/// | Behavior | When the observation date |
/// | --- | --- |
/// | Deep Roost | ends SLUMBER_QUIET_DAYS or more quiet days |
/// | Roost | ends ROOST_QUIET_DAYS or more quiet days |
/// | Fire breath | is the first day with contributions in its Monday-Sunday week |
/// | Skyrush | falls within seven days of the total crossing a milestone |
/// | Skyrush | is a Sunday that finishes a busy week |
/// | Soar | is anything else |
///
/// A finished week is busy when at most one in ten of the latest
/// SKYRUSH_COMPARED_WEEKS complete weeks before it match or beat its total, and at
/// least SKYRUSH_MIN_COMPLETE_WEEKS weeks are compared. So a steady account cruises,
/// and the dragon rushes at most one day a week beyond milestones. This reads no clock
/// and changes no growth, colors, or marks.
pub fn select_behavior(dragon_development: &DragonDevelopment) -> Behavior {
    let recent_activity = &dragon_development.recent_activity;
    if recent_activity.quiet_day_count >= SLUMBER_QUIET_DAYS {
        Behavior::Slumber
    } else if recent_activity.quiet_day_count >= ROOST_QUIET_DAYS {
        Behavior::Roost
    } else if is_first_contribution_of_week(recent_activity) {
        Behavior::FireBreath
    } else if has_crossed_milestone(dragon_development.total_contributions, recent_activity)
        || is_finished_busy_week(recent_activity)
    {
        Behavior::Skyrush
    } else {
        Behavior::Soar
    }
}

fn is_first_contribution_of_week(recent_activity: &RecentActivity) -> bool {
    matches!(
        recent_activity.observation_week_contributions.split_last(),
        Some((&observed_day, earlier_days))
            if observed_day > 0 && earlier_days.iter().all(|&day_contributions| day_contributions == 0)
    )
}

fn has_crossed_milestone(total_contributions: u64, recent_activity: &RecentActivity) -> bool {
    let earlier_total = total_contributions.saturating_sub(recent_activity.recent_contributions);
    SKYRUSH_MILESTONES
        .iter()
        .any(|&milestone| earlier_total < milestone && milestone <= total_contributions)
}

fn is_finished_busy_week(recent_activity: &RecentActivity) -> bool {
    let finished_week = &recent_activity.observation_week_contributions;
    let complete_weeks = &recent_activity.complete_week_contributions;
    let compared_weeks =
        &complete_weeks[complete_weeks.len().saturating_sub(SKYRUSH_COMPARED_WEEKS)..];
    let week_total: u64 = finished_week.iter().sum();
    let matching_week_count = compared_weeks
        .iter()
        .filter(|&&week_contributions| week_contributions >= week_total)
        .count();
    finished_week.len() == DAYS_PER_WEEK
        && compared_weeks.len() >= SKYRUSH_MIN_COMPLETE_WEEKS
        && matching_week_count * SKYRUSH_WEEK_SHARE_DENOMINATOR <= compared_weeks.len()
}
