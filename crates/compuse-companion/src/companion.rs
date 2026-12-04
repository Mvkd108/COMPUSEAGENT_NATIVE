use crate::attention::{Attention, AttentionPolicy, Intervention, Response};
use crate::detect::{Detector, default_detectors};
use crate::time::{Clock, HOUR_MS};
use crate::world::{ItemStatus, Observation, World};

pub const SNOOZE_MS: u64 = 3 * HOUR_MS;

pub struct Companion {
    world: World,
    detectors: Vec<Box<dyn Detector>>,
    attention: Attention,
    clock: Clock,
}

impl Companion {
    pub fn new(clock: Clock, policy: AttentionPolicy) -> Self {
        Self {
            world: World::default(),
            detectors: default_detectors(),
            attention: Attention::new(policy, clock),
            clock,
        }
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn observe(&mut self, observation: &Observation) -> Vec<u64> {
        self.world.record(observation);
        self.world.attach_artifacts(observation);
        let proposals: Vec<_> = self
            .detectors
            .iter()
            .flat_map(|detector| detector.detect(observation, &self.world, self.clock))
            .collect();
        proposals
            .into_iter()
            .filter_map(|proposal| self.world.propose(proposal, observation))
            .collect()
    }

    pub fn review(&mut self, now_ms: u64, focus: Option<(&str, &str)>) -> Vec<Intervention> {
        self.attention.review(&mut self.world, now_ms, focus)
    }

    pub fn respond(&mut self, item: u64, response: Response, now_ms: u64) -> bool {
        let Some(found) = self.world.item(item).cloned() else {
            return false;
        };
        self.attention.record_response(&found, response);
        match response {
            Response::Acted => true,
            Response::Snoozed => self.world.set_status(
                item,
                ItemStatus::Snoozed {
                    until_ms: now_ms + SNOOZE_MS,
                },
            ),
            Response::Dismissed => self
                .world
                .set_status(item, ItemStatus::Dismissed { at_ms: now_ms }),
        }
    }

    pub fn attention(&self) -> &Attention {
        &self.attention
    }
}
