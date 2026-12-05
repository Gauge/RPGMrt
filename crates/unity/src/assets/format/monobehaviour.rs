use super::endian::{checked_length, Endian, EndianReader};
use super::serialized::{ObjectInfo, SerializedFile};
use super::source::{Region, RegionCursor};
use super::{Error, Result};

pub const MONO_BEHAVIOUR_CLASS_ID: i32 = 114;
pub const MONO_SCRIPT_CLASS_ID: i32 = 115;

const NO_TARGET_PLATFORM: i32 = -2;

/// Limits applied while reading the fixed `MonoBehaviour` header, `MonoScript`
/// metadata, and an embedded-TypeTree JSON representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonoBehaviourReadLimits {
    pub maximum_string_bytes: usize,
    pub maximum_total_string_bytes: usize,
}

impl Default for MonoBehaviourReadLimits {
    fn default() -> Self {
        Self {
            maximum_string_bytes: 16 * 1024 * 1024,
            maximum_total_string_bytes: 64 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ObjectReference {
    pub file_id: i32,
    pub path_id: i64,
}

impl ObjectReference {
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.path_id == 0 || self.file_id < 0
    }
}

/// The engine-owned prefix common to every serialized `MonoBehaviour`.
/// Script-defined fields follow these values in the object payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoBehaviour {
    pub path_id: i64,
    pub game_object: ObjectReference,
    pub enabled: u8,
    pub script: ObjectReference,
    pub name: String,
}

/// Metadata stored in a `MonoScript` object and used to locate the managed
/// type that supplies a stripped `MonoBehaviour` schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoScript {
    pub path_id: i64,
    pub name: String,
    pub execution_order: Option<i32>,
    pub class_name: String,
    pub namespace: String,
    pub assembly_name: String,
    pub is_editor_script: Option<bool>,
}

/// Reads the stable engine-owned prefix and returns the source-bound bytes
/// occupied by the script-defined fields that follow `m_Name`.
///
/// The returned region is intentionally untyped. Callers must already know
/// the matching managed schema (for example, the verified `CubismMoc` byte
/// array layout) before interpreting it.
pub fn read_mono_behaviour_with_script_data(
    file: &SerializedFile,
    object_index: usize,
    limits: MonoBehaviourReadLimits,
) -> Result<(MonoBehaviour, Region)> {
    let mut reader = ObjectPayloadReader::new(
        file,
        object_index,
        MONO_BEHAVIOUR_CLASS_ID,
        "MonoBehaviour",
        limits,
    )?;
    reader.read_editor_extension_prefix()?;
    let game_object = reader.read_pptr()?;
    let enabled = reader.reader.read_u8()?;
    reader.align(4)?;
    let script = reader.read_pptr()?;
    let name = reader.read_aligned_string("MonoBehaviour name")?;
    let script_data_offset = reader.reader.position()?;
    let script_data_length = reader
        .region
        .len()
        .checked_sub(script_data_offset)
        .ok_or_else(|| Error::invalid_data("MonoBehaviour script-data offset is out of range"))?;
    let script_data = reader
        .region
        .subregion(script_data_offset, script_data_length)?;

    Ok((
        MonoBehaviour {
            path_id: reader.path_id,
            game_object,
            enabled,
            script,
            name,
        },
        script_data,
    ))
}

/// Reads the source-bound metadata needed to identify the managed class behind
/// a `MonoBehaviour`. This parses only Unity's documented, version-gated
/// `MonoScript` fields and never opens or executes the named assembly.
pub fn read_mono_script(
    file: &SerializedFile,
    object_index: usize,
    limits: MonoBehaviourReadLimits,
) -> Result<MonoScript> {
    if file.unity_version.is_stripped() {
        return Err(Error::unsupported(
            "MonoScript metadata requires a Unity version because its layout is version-dependent",
        ));
    }
    let version = file.unity_version.components();
    let mut reader = ObjectPayloadReader::new(
        file,
        object_index,
        MONO_SCRIPT_CLASS_ID,
        "MonoScript",
        limits,
    )?;
    reader.read_editor_extension_prefix()?;
    let name = reader.read_aligned_string("MonoScript name")?;

    let execution_order = if version >= (3, 4, 0) {
        let value = reader.reader.read_i32()?;
        if version < (5, 0, 0) {
            reader.skip(4, "MonoScript properties hash")?;
        } else {
            reader.skip(16, "MonoScript properties hash")?;
        }
        Some(value)
    } else {
        None
    };
    if version < (3, 0, 0) {
        let _path_name = reader.read_aligned_string("MonoScript legacy path name")?;
    }
    let class_name = reader.read_aligned_string("MonoScript class name")?;
    let namespace = if version >= (3, 0, 0) {
        reader.read_aligned_string("MonoScript namespace")?
    } else {
        String::new()
    };
    let assembly_name = reader.read_aligned_string("MonoScript assembly name")?;
    let is_editor_script = if version < (2018, 2, 0) {
        Some(reader.reader.read_bool()?)
    } else {
        None
    };

    Ok(MonoScript {
        path_id: reader.path_id,
        name,
        execution_order,
        class_name,
        namespace,
        assembly_name,
        is_editor_script,
    })
}

fn require_object_class<'a>(
    file: &'a SerializedFile,
    object_index: usize,
    expected_class_id: i32,
    class_name: &str,
) -> Result<&'a ObjectInfo> {
    let object = file.objects.get(object_index).ok_or_else(|| {
        Error::invalid_data(format!(
            "serialized object index {object_index} is out of range"
        ))
    })?;
    if object.class_id != expected_class_id {
        return Err(Error::unsupported(format!(
            "object {} has class ID {}, not {class_name} ({expected_class_id})",
            object.path_id, object.class_id
        )));
    }
    Ok(object)
}

struct ObjectPayloadReader {
    reader: EndianReader<RegionCursor>,
    region: Region,
    absolute_start: u64,
    path_id: i64,
    target_platform: i32,
    format_version: u32,
    limits: MonoBehaviourReadLimits,
    string_bytes_read: usize,
}

impl ObjectPayloadReader {
    fn new(
        file: &SerializedFile,
        object_index: usize,
        expected_class_id: i32,
        class_name: &str,
        limits: MonoBehaviourReadLimits,
    ) -> Result<Self> {
        let object = require_object_class(file, object_index, expected_class_id, class_name)?;
        let region = file.object_region(object_index)?;
        let endian = if file.header.endianness == 0 {
            Endian::Little
        } else {
            Endian::Big
        };
        Ok(Self {
            reader: EndianReader::new(region.cursor(), endian),
            region,
            absolute_start: object.byte_start,
            path_id: object.path_id,
            target_platform: file.target_platform,
            format_version: file.header.version.0,
            limits,
            string_bytes_read: 0,
        })
    }

    fn read_editor_extension_prefix(&mut self) -> Result<()> {
        if self.target_platform == NO_TARGET_PLATFORM {
            self.skip(4, "Object hide flags")?;
            let _prefab_parent = self.read_pptr()?;
            let _prefab_internal = self.read_pptr()?;
        }
        Ok(())
    }

    fn read_pptr(&mut self) -> Result<ObjectReference> {
        let file_id = self.reader.read_i32()?;
        let path_id = if self.format_version < 14 {
            i64::from(self.reader.read_i32()?)
        } else {
            self.reader.read_i64()?
        };
        Ok(ObjectReference { file_id, path_id })
    }

    fn read_aligned_string(&mut self, field: &str) -> Result<String> {
        let length = checked_length(self.reader.read_i32()?, field)?;
        if length > self.limits.maximum_string_bytes {
            return Err(Error::invalid_data(format!(
                "{field} is {length} bytes, exceeding limit {}",
                self.limits.maximum_string_bytes
            )));
        }
        self.string_bytes_read = self
            .string_bytes_read
            .checked_add(length)
            .ok_or_else(|| Error::invalid_data("MonoBehaviour string byte budget overflowed"))?;
        if self.string_bytes_read > self.limits.maximum_total_string_bytes {
            return Err(Error::invalid_data(format!(
                "MonoBehaviour strings exceed the {} byte total limit",
                self.limits.maximum_total_string_bytes
            )));
        }
        let value = self.reader.read_utf8(length)?;
        if length != 0 {
            self.align(4)?;
        }
        Ok(value)
    }

    fn skip(&mut self, length: u64, field: &str) -> Result<()> {
        let position = self.reader.position()?;
        let target = position
            .checked_add(length)
            .ok_or_else(|| Error::invalid_data(format!("{field} position overflowed")))?;
        if target > self.region.len() {
            return Err(Error::invalid_data(format!(
                "{field} ends at {target}, beyond object size {}",
                self.region.len()
            )));
        }
        self.reader.set_position(target)
    }

    fn align(&mut self, alignment: u64) -> Result<()> {
        let position = self.reader.position()?;
        let absolute = self
            .absolute_start
            .checked_add(position)
            .ok_or_else(|| Error::invalid_data("object alignment position overflowed"))?;
        let remainder = absolute % alignment;
        if remainder == 0 {
            return Ok(());
        }
        self.skip(alignment - remainder, "object alignment")
    }
}
