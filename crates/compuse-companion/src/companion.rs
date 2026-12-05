use crate::attention::{Attention, AttentionPolicy, Intervention, Response};
use crate::contract::{self, Method};
use crate::detect::{Detector, Proposal, default_detectors};
use crate::time::{Clock, HOUR_MS};
use crate::world::{Author, ItemKind, ItemStatus, Observation, Party, World};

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
        let contract = match &observation.author {
            Author::Other(sender) => {
                contract::find(&observation.text).map(|found| (sender.clone(), found))
            }
            _ => None,
        };
        let Some((sender, contract)) = contract else {
            return self.detect(observation, false);
        };
        let human = Observation {
            text: contract::human_text(&observation.text),
            ..observation.clone()
        };
        let mut created = self.detect(&human, true);
        if let Some(existing) = self.world.contracted(&contract.uid) {
            let from_requester = self
                .world
                .item(existing)
                .is_some_and(|item| item.counterpart.as_deref() == Some(sender.as_str()));
            if from_requester {
                self.world
                    .apply_contract(existing, &contract, &sender, observation.at_ms);
            }
            return created;
        }
        if contract.method != Method::Request {
            return created;
        }
        let deliverable = contract.deliverable.clone().unwrap_or_default();
        let proposal = Proposal {
            kind: ItemKind::Request,
            owner: Party::User,
            counterpart: Some(sender.clone()),
            summary: deliverable.clone(),
            due_ms: contract.due_ms(),
            evidence: format!("{sender}'s assistant sent agreed terms: {deliverable}"),
            confidence: 1.0,
            follow_up: false,
        };
        if let Some(id) = self.world.propose(proposal, &human) {
            self.world.bind_contract(id, &contract);
            created.push(id);
        }
        created
    }

    fn detect(&mut self, observation: &Observation, contracted: bool) -> Vec<u64> {
        let proposals: Vec<_> = self
            .detectors
            .iter()
            .flat_map(|detector| detector.detect(observation, &self.world, self.clock))
            .filter(|proposal| !contracted || proposal.kind != ItemKind::Request)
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
