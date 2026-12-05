//! Free-form element attributes shared by data mapping and selectors.
//!
//! Attributes live in side tables on the store so the core node and edge
//! payloads stay untouched. Each table maps an element to its key table.

use std::collections::HashMap;

use petgraph::stable_graph::{EdgeIndex, NodeIndex};

use crate::events::GraphChangeEvent;
use crate::store::GraphStore;

/// Free-form value carried by one attribute key.
///
/// Scalars stay first-class so style mapping and selectors can compare them
/// cheaply. `Json` carries arbitrary structured payloads — a consumer's node
/// config, for example — without forcing them into a flattened scalar scheme.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "json-io", derive(serde::Serialize, serde::Deserialize))]
pub enum DataValue {
    Text(String),
    Number(f64),
    Flag(bool),
    /// Structured value (object, array, or any nested JSON shape).
    Json(serde_json::Value),
}

impl DataValue {
    /// Numeric view of the value; text, flags and structured values have none.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            DataValue::Number(value) => Some(*value),
            DataValue::Text(_) | DataValue::Flag(_) | DataValue::Json(_) => None,
        }
    }

    /// Text view of the value; numbers, flags and structured values have none.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            DataValue::Text(value) => Some(value.as_str()),
            DataValue::Number(_) | DataValue::Flag(_) | DataValue::Json(_) => None,
        }
    }

    /// Flag view of the value; numbers, text and structured values have none.
    pub fn as_flag(&self) -> Option<bool> {
        match self {
            DataValue::Flag(value) => Some(*value),
            DataValue::Text(_) | DataValue::Number(_) | DataValue::Json(_) => None,
        }
    }

    /// Structured view of the value; scalars have none.
    pub fn as_json(&self) -> Option<&serde_json::Value> {
        match self {
            DataValue::Json(value) => Some(value),
            DataValue::Text(_) | DataValue::Number(_) | DataValue::Flag(_) => None,
        }
    }

    /// Builds a structured value from any serializable payload.
    #[cfg(feature = "json-io")]
    pub fn from_serializable<T: serde::Serialize>(value: &T) -> Self {
        DataValue::Json(serde_json::to_value(value).unwrap_or(serde_json::Value::Null))
    }

    /// Builds a structured value from an owned JSON value.
    pub fn from_json(value: serde_json::Value) -> Self {
        DataValue::Json(value)
    }
}

/// True when `key` may name an attribute.
pub fn valid_attr_key(key: &str) -> bool {
    !key.is_empty() && !key.chars().any(|point| point.is_whitespace())
}

impl GraphStore {
    /// Attribute table of `node`; empty when absent or removed.
    pub fn node_attrs(&self, node: NodeIndex) -> HashMap<String, DataValue> {
        self.node_attr_table.get(&node).cloned().unwrap_or_default()
    }

    /// Borrowed attribute table of `node` for hot paths; none when absent.
    ///
    /// Callers keep one empty table per frame and fall back to it, so per-node
    /// clones disappear from style resolution without heap work per node.
    pub fn node_attrs_ref(&self, node: NodeIndex) -> Option<&HashMap<String, DataValue>> {
        self.node_attr_table.get(&node)
    }

    /// Single attribute of `node`, if present.
    pub fn node_attr(&self, node: NodeIndex, key: &str) -> Option<DataValue> {
        self.node_attr_table
            .get(&node)
            .and_then(|table| table.get(key).cloned())
    }

    /// Stores one node attribute; rejects blank keys and missing nodes.
    pub fn set_node_attr(
        &mut self,
        node: NodeIndex,
        key: impl Into<String>,
        value: DataValue,
    ) -> bool {
        let key = key.into();
        if !valid_attr_key(&key) || self.graph.node_weight(node).is_none() {
            return false;
        }
        self.before_mutation();
        self.node_attr_table
            .entry(node)
            .or_default()
            .insert(key, value);
        self.announce(GraphChangeEvent::NodeAttrChanged(node));
        true
    }

    /// Removes one node attribute; false when absent.
    pub fn remove_node_attr(&mut self, node: NodeIndex, key: &str) -> bool {
        let present = self
            .node_attr_table
            .get(&node)
            .is_some_and(|table| table.contains_key(key));
        if !present {
            return false;
        }
        self.before_mutation();
        let removed = self
            .node_attr_table
            .get_mut(&node)
            .is_some_and(|table| table.remove(key).is_some());
        if removed {
            self.announce(GraphChangeEvent::NodeAttrChanged(node));
        }
        removed
    }

    /// Attribute table of `edge`; empty when absent or removed.
    pub fn edge_attrs(&self, edge: EdgeIndex) -> HashMap<String, DataValue> {
        self.edge_attr_table.get(&edge).cloned().unwrap_or_default()
    }

    /// Borrowed attribute table of `edge` for hot paths; none when absent.
    pub fn edge_attrs_ref(&self, edge: EdgeIndex) -> Option<&HashMap<String, DataValue>> {
        self.edge_attr_table.get(&edge)
    }

    /// Single attribute of `edge`, if present.
    pub fn edge_attr(&self, edge: EdgeIndex, key: &str) -> Option<DataValue> {
        self.edge_attr_table
            .get(&edge)
            .and_then(|table| table.get(key).cloned())
    }

    /// Stores one edge attribute; rejects blank keys and missing edges.
    pub fn set_edge_attr(
        &mut self,
        edge: EdgeIndex,
        key: impl Into<String>,
        value: DataValue,
    ) -> bool {
        let key = key.into();
        if !valid_attr_key(&key) || self.graph.edge_weight(edge).is_none() {
            return false;
        }
        self.before_mutation();
        self.edge_attr_table
            .entry(edge)
            .or_default()
            .insert(key, value);
        self.announce(GraphChangeEvent::EdgeAttrChanged(edge));
        true
    }

    /// Removes one edge attribute; false when absent.
    pub fn remove_edge_attr(&mut self, edge: EdgeIndex, key: &str) -> bool {
        let present = self
            .edge_attr_table
            .get(&edge)
            .is_some_and(|table| table.contains_key(key));
        if !present {
            return false;
        }
        self.before_mutation();
        let removed = self
            .edge_attr_table
            .get_mut(&edge)
            .is_some_and(|table| table.remove(key).is_some());
        if removed {
            self.announce(GraphChangeEvent::EdgeAttrChanged(edge));
        }
        removed
    }

    pub(crate) fn drop_node_attrs(&mut self, node: NodeIndex) {
        self.node_attr_table.remove(&node);
    }

    pub(crate) fn drop_edge_attrs(&mut self, edge: EdgeIndex) {
        self.edge_attr_table.remove(&edge);
    }

    pub(crate) fn clear_attr_tables(&mut self) {
        self.node_attr_table.clear();
        self.edge_attr_table.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_views_stay_typed() {
        assert_eq!(DataValue::Number(2.0).as_number(), Some(2.0));
        assert_eq!(DataValue::Text("a".into()).as_text(), Some("a"));
        assert_eq!(DataValue::Flag(true).as_flag(), Some(true));
        assert_eq!(DataValue::Text("a".into()).as_number(), None);
        assert_eq!(DataValue::Number(1.0).as_text(), None);
        assert_eq!(DataValue::Number(1.0).as_flag(), None);
    }

    #[test]
    fn json_value_carries_structured_payloads() {
        let payload = serde_json::json!({ "kind": "LLM", "model": "gpt-x", "n": 3 });
        let value = DataValue::from_json(payload.clone());
        assert_eq!(value.as_json(), Some(&payload));
        assert_eq!(value.as_number(), None);
        assert_eq!(value.as_text(), None);
        assert_eq!(value.as_flag(), None);
        assert_eq!(DataValue::Number(1.0).as_json(), None);
    }

    #[cfg(feature = "json-io")]
    #[test]
    fn serializable_payload_round_trips_through_json_value() {
        #[derive(serde::Serialize)]
        struct Config {
            model: String,
            temperature: f64,
        }
        let config = Config {
            model: "gpt-x".into(),
            temperature: 0.5,
        };
        let value = DataValue::from_serializable(&config);
        let json = value.as_json().expect("structured payload");
        assert_eq!(json["model"], "gpt-x");
        assert_eq!(json["temperature"], 0.5);
    }

    #[test]
    fn blank_keys_are_rejected() {
        assert!(!valid_attr_key(""));
        assert!(!valid_attr_key("has space"));
        assert!(valid_attr_key("weight_1"));
    }
}
