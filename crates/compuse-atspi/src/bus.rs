use std::collections::HashMap;
use std::fmt;

use compuse_agent::{
    Backend, BackendError, Bounds, Command, ElementHandle, RawElement, RawSnapshot,
};
use futures_util::future::{join_all, join4};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::mapping::{
    COORD_SCREEN, NodeFacts, SCROLL_ANYWHERE, action_for, application_matches, capabilities,
    decode_handle, element_states, encode_handle, has_state, interface, is_password, role_for,
    state,
};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const MAX_NODES: usize = 3000;
const MAX_DEPTH: u16 = 64;
const MAX_TEXT_CHARS: i32 = 4000;

#[derive(Debug)]
pub enum AttachError {
    NoAccessibilityBus(String),
    NoSuchApplication(String),
}

impl fmt::Display for AttachError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAccessibilityBus(reason) => write!(
                formatter,
                "could not reach the AT-SPI accessibility bus ({reason}); is at-spi2-core running in this session?"
            ),
            Self::NoSuchApplication(name) => {
                write!(formatter, "no accessible application named {name:?}")
            }
        }
    }
}

impl std::error::Error for AttachError {}

type Reference = (String, OwnedObjectPath);

pub struct AtspiBackend {
    connection: Connection,
    bus: String,
    root: String,
    application: String,
}

fn accessibility_bus() -> Result<Connection, AttachError> {
    let failed = |error: zbus::Error| AttachError::NoAccessibilityBus(error.to_string());
    let session = Connection::session().map_err(failed)?;
    let address: String = session
        .call_method(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            Some("org.a11y.Bus"),
            "GetAddress",
            &(),
        )
        .and_then(|reply| reply.body().deserialize())
        .map_err(failed)?;
    zbus::blocking::connection::Builder::address(address.as_str())
        .and_then(|builder| builder.build())
        .map_err(failed)
}

fn call<B, R>(
    connection: &Connection,
    bus: &str,
    path: &str,
    iface: &str,
    method: &str,
    body: &B,
) -> Result<R, BackendError>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> serde::de::Deserialize<'d> + zbus::zvariant::Type,
{
    let reply = connection
        .call_method(Some(bus), path, Some(iface), method, body)
        .map_err(|error| match error {
            zbus::Error::MethodError(..) => BackendError::StaleElement,
            _ => BackendError::Unavailable,
        })?;
    reply.body().deserialize().map_err(|_| BackendError::Failed)
}

fn property(
    connection: &Connection,
    bus: &str,
    path: &str,
    name: &str,
) -> Result<OwnedValue, BackendError> {
    call(
        connection,
        bus,
        path,
        interface::PROPERTIES,
        "Get",
        &(interface::ACCESSIBLE, name),
    )
}

async fn ask<B, R>(
    connection: &zbus::Connection,
    bus: &str,
    path: &str,
    iface: &str,
    method: &str,
    body: &B,
) -> Result<R, BackendError>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> serde::de::Deserialize<'d> + zbus::zvariant::Type,
{
    let reply = connection
        .call_method(Some(bus), path, Some(iface), method, body)
        .await
        .map_err(|error| match error {
            zbus::Error::MethodError(..) => BackendError::StaleElement,
            _ => BackendError::Unavailable,
        })?;
    reply.body().deserialize().map_err(|_| BackendError::Failed)
}

struct Fetched {
    element: RawElement,
    showing: bool,
    children: Vec<(String, String)>,
}

fn text_of(value: Option<&OwnedValue>) -> Option<String> {
    value.and_then(|value| String::try_from(value.clone()).ok())
}

async fn fetch(
    connection: &zbus::Connection,
    bus: &str,
    path: &str,
    depth: u16,
) -> Result<Fetched, BackendError> {
    let (role, states, interfaces, properties) = join4(
        ask::<_, u32>(connection, bus, path, interface::ACCESSIBLE, "GetRole", &()),
        ask::<_, Vec<u32>>(
            connection,
            bus,
            path,
            interface::ACCESSIBLE,
            "GetState",
            &(),
        ),
        ask::<_, Vec<String>>(
            connection,
            bus,
            path,
            interface::ACCESSIBLE,
            "GetInterfaces",
            &(),
        ),
        ask::<_, HashMap<String, OwnedValue>>(
            connection,
            bus,
            path,
            interface::PROPERTIES,
            "GetAll",
            &(interface::ACCESSIBLE,),
        ),
    )
    .await;
    let (role, states, interfaces, properties) = (role?, states?, interfaces?, properties?);
    let has = |name: &str| interfaces.iter().any(|item| item == name);
    let password = is_password(role);
    let name = text_of(properties.get("Name")).unwrap_or_default();
    let automation_id = text_of(properties.get("AccessibleId")).filter(|id| !id.is_empty());
    let child_count = properties
        .get("ChildCount")
        .and_then(|value| i32::try_from(value).ok())
        .unwrap_or(0);
    let showing = depth == 0 || has_state(&states, state::SHOWING);
    let read_text =
        !password && has(interface::TEXT) && (has(interface::EDITABLE_TEXT) || name.is_empty());
    let (actions, text, extents, children) = join4(
        async {
            if has(interface::ACTION) {
                ask::<_, Vec<(String, String, String)>>(
                    connection,
                    bus,
                    path,
                    interface::ACTION,
                    "GetActions",
                    &(),
                )
                .await
                .map(|items| items.into_iter().map(|(name, _, _)| name).collect())
                .unwrap_or_default()
            } else {
                Vec::new()
            }
        },
        async {
            if read_text {
                ask::<_, String>(
                    connection,
                    bus,
                    path,
                    interface::TEXT,
                    "GetText",
                    &(0i32, MAX_TEXT_CHARS),
                )
                .await
                .ok()
            } else {
                None
            }
        },
        async {
            if has(interface::COMPONENT) {
                ask::<_, (i32, i32, i32, i32)>(
                    connection,
                    bus,
                    path,
                    interface::COMPONENT,
                    "GetExtents",
                    &(COORD_SCREEN,),
                )
                .await
                .ok()
            } else {
                None
            }
        },
        async {
            if showing && child_count > 0 {
                ask::<_, Vec<Reference>>(
                    connection,
                    bus,
                    path,
                    interface::ACCESSIBLE,
                    "GetChildren",
                    &(),
                )
                .await
                .unwrap_or_default()
            } else {
                Vec::new()
            }
        },
    )
    .await;
    let editable = has(interface::EDITABLE_TEXT);
    let (name, value) = match (editable, text) {
        (true, text) => (name, text),
        (false, Some(text)) => (text, None),
        (false, None) => (name, None),
    };
    let bounds = extents
        .map(|(x, y, width, height)| Bounds {
            x,
            y,
            width,
            height,
        })
        .unwrap_or_default();
    let element = RawElement {
        handle: encode_handle(bus, path),
        depth,
        role: role_for(role),
        name: if password { String::new() } else { name },
        value: if password { None } else { value },
        is_password: password,
        states: element_states(role, &states),
        capabilities: capabilities(&NodeFacts {
            role,
            states: &states,
            interfaces: &interfaces,
            actions: &actions,
        }),
        bounds,
        automation_id,
    };
    Ok(Fetched {
        element,
        showing,
        children: children
            .into_iter()
            .map(|(bus, path)| (bus, path.as_str().to_owned()))
            .collect(),
    })
}

async fn walk(
    connection: &zbus::Connection,
    root: (String, String),
) -> Result<Vec<RawElement>, BackendError> {
    let mut nodes: Vec<Option<Fetched>> = Vec::new();
    let mut kids: Vec<Vec<usize>> = Vec::new();
    let mut level: Vec<(usize, String, String)> = vec![(0, root.0, root.1)];
    nodes.push(None);
    kids.push(Vec::new());
    let mut depth = 0u16;
    while !level.is_empty() {
        let results = join_all(
            level
                .iter()
                .map(|(_, bus, path)| fetch(connection, bus, path, depth)),
        )
        .await;
        let mut next = Vec::new();
        for ((index, _, _), result) in level.iter().zip(results) {
            let Ok(fetched) = result else {
                if depth == 0 {
                    return Err(BackendError::Unavailable);
                }
                continue;
            };
            if depth < MAX_DEPTH {
                for (bus, path) in &fetched.children {
                    if nodes.len() >= MAX_NODES {
                        break;
                    }
                    let child = nodes.len();
                    nodes.push(None);
                    kids.push(Vec::new());
                    kids[*index].push(child);
                    next.push((child, bus.clone(), path.clone()));
                }
            }
            nodes[*index] = Some(fetched);
        }
        level = next;
        depth += 1;
    }
    let mut elements = Vec::new();
    let mut stack = vec![0usize];
    while let Some(index) = stack.pop() {
        let Some(fetched) = nodes[index].take() else {
            continue;
        };
        if !fetched.showing {
            continue;
        }
        elements.push(fetched.element);
        stack.extend(kids[index].iter().rev());
    }
    Ok(elements)
}

pub fn applications() -> Result<Vec<String>, AttachError> {
    let connection = accessibility_bus()?;
    let children: Vec<Reference> = call(
        &connection,
        REGISTRY,
        ROOT,
        interface::ACCESSIBLE,
        "GetChildren",
        &(),
    )
    .map_err(|_| AttachError::NoAccessibilityBus("the registry did not answer".to_owned()))?;
    Ok(children
        .iter()
        .filter_map(|(bus, path)| {
            property(&connection, bus, path.as_str(), "Name")
                .ok()
                .and_then(|value| String::try_from(value).ok())
        })
        .collect())
}

impl AtspiBackend {
    pub fn attach(application: &str) -> Result<Self, AttachError> {
        let connection = accessibility_bus()?;
        let children: Vec<Reference> = call(
            &connection,
            REGISTRY,
            ROOT,
            interface::ACCESSIBLE,
            "GetChildren",
            &(),
        )
        .map_err(|_| AttachError::NoAccessibilityBus("the registry did not answer".to_owned()))?;
        for (bus, path) in children {
            let name = property(&connection, &bus, path.as_str(), "Name")
                .ok()
                .and_then(|value| String::try_from(value).ok())
                .unwrap_or_default();
            if application_matches(application, &name) {
                return Ok(Self {
                    connection,
                    bus,
                    root: path.as_str().to_owned(),
                    application: name,
                });
            }
        }
        Err(AttachError::NoSuchApplication(application.to_owned()))
    }

    pub fn application(&self) -> &str {
        &self.application
    }

    fn call<B, R>(
        &self,
        bus: &str,
        path: &str,
        iface: &str,
        method: &str,
        body: &B,
    ) -> Result<R, BackendError>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
        R: for<'d> serde::de::Deserialize<'d> + zbus::zvariant::Type,
    {
        call(&self.connection, bus, path, iface, method, body)
    }

    fn select(&self, bus: &str, path: &str) -> Result<(), BackendError> {
        let (parent_bus, parent_path): Reference = self
            .call(
                bus,
                path,
                interface::PROPERTIES,
                "Get",
                &(interface::ACCESSIBLE, "Parent"),
            )
            .and_then(|value: OwnedValue| {
                Reference::try_from(value).map_err(|_| BackendError::Failed)
            })?;
        let index: i32 = self.call(bus, path, interface::ACCESSIBLE, "GetIndexInParent", &())?;
        let selected: bool = self.call(
            &parent_bus,
            parent_path.as_str(),
            interface::SELECTION,
            "SelectChild",
            &(index,),
        )?;
        selected.then_some(()).ok_or(BackendError::Failed)
    }
}

impl Backend for AtspiBackend {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        let elements = async_io::block_on(walk(
            self.connection.inner(),
            (self.bus.clone(), self.root.clone()),
        ))?;
        Ok(RawSnapshot {
            application: self.application.clone(),
            elements,
        })
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        let (bus, path) = target
            .and_then(decode_handle)
            .ok_or(BackendError::Unsupported)?;
        match command {
            Command::Invoke | Command::Toggle | Command::Expand | Command::Collapse => {
                let actions: Vec<(String, String, String)> =
                    self.call(bus, path, interface::ACTION, "GetActions", &())?;
                let names: Vec<String> = actions.into_iter().map(|(name, _, _)| name).collect();
                let index = action_for(command, &names).ok_or(BackendError::Unsupported)?;
                let done: bool = self.call(bus, path, interface::ACTION, "DoAction", &(index,))?;
                done.then_some(()).ok_or(BackendError::Failed)
            }
            Command::SetValue(text) => {
                let role: u32 = self.call(bus, path, interface::ACCESSIBLE, "GetRole", &())?;
                if is_password(role) {
                    return Err(BackendError::Unsupported);
                }
                let done: bool = self.call(
                    bus,
                    path,
                    interface::EDITABLE_TEXT,
                    "SetTextContents",
                    &(text.as_str(),),
                )?;
                done.then_some(()).ok_or(BackendError::Failed)
            }
            Command::Focus => {
                let done: bool = self.call(bus, path, interface::COMPONENT, "GrabFocus", &())?;
                done.then_some(()).ok_or(BackendError::Failed)
            }
            Command::ScrollIntoView => {
                let done: bool = self.call(
                    bus,
                    path,
                    interface::COMPONENT,
                    "ScrollTo",
                    &(SCROLL_ANYWHERE,),
                )?;
                done.then_some(()).ok_or(BackendError::Failed)
            }
            Command::Select => self.select(bus, path),
            Command::Scroll(_)
            | Command::Key(_)
            | Command::Navigate(_)
            | Command::Tool { .. }
            | Command::Show => Err(BackendError::Unsupported),
        }
    }
}
