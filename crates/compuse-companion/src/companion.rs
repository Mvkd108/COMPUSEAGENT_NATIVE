use crate::attention::{Attention, AttentionPolicy, Intervention};
use crate::detect::{Detector, default_detectors};
use crate::time::Clock;
use crate::world::{Observation, World};

pub struct Companion {
    world: World,
    detectors: Vec<Box<dyn Detector>>,
    attention: Attention,
    clock: Clock,
}

impl Companion {
    pub fn new(clock: Clock, policy: AttentionPolicy) -> Self {
        Self::with_world(clock, policy, World::default())
    }

    pub fn with_world(clock: Clock, policy: AttentionPolicy, world: World) -> Self {
        Self {
            world,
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
}
