use mod_api::*;
use std::sync::OnceLock;

pub const HIVE: &str = "strangely_charming:auto_harvest_beehive";
const ATTACHMENT: &str = "strangely_charming:harvest_tool";

static HIVE_TYPE: OnceLock<(BlockEntityTypeKey, BlockKey)> = OnceLock::new();
static PRODUCTS: OnceLock<(ItemKey, ItemKey)> = OnceLock::new();
static HARVEST_ITEMS: OnceLock<(ItemKey, ItemKey)> = OnceLock::new();
static TOOL: std::sync::OnceLock<AttachmentKey<StackList<ItemResource>>> = std::sync::OnceLock::new();
fn register_tool(r: &mut dyn Registrar) -> AttachmentKey<StackList<ItemResource>> {
    r.register_attachment_type(AttachmentDescriptor::new("strangely_charming:harvest_tool", StackList::<ItemResource>::new).serialize(ITEM_STACKS)).expect("register strangely_charming:harvest_tool")
}

fn is_shears(host: &dyn Host, item: ItemKey) -> bool {
    HARVEST_ITEMS
        .get()
        .is_some_and(|(shears, _)| item == *shears)
        || Identifier::parse_namespaced("strangely_charming:shears")
            .and_then(|name| host.tags().key(&name))
            .is_some_and(|tag| host.tags().is_in_tag(item, tag.typed()) == Some(true))
}

pub(super) fn is_harvest_item(host: &dyn Host, item: ItemKey) -> bool {
    HARVEST_ITEMS
        .get()
        .is_some_and(|(_, bottles)| item == *bottles || is_shears(host, item))
}

pub(super) struct HiveToolSlot {
    storage: AttachedItems,
    can_extract: bool,
}

impl ResourceHandler<ItemResource> for HiveToolSlot {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.storage.size(host)
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.storage.resource(host, index)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.storage.amount(host, index)
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        if resource.is_none_or(|kind| is_harvest_item(host, kind.item())) {
            self.storage.capacity(host, index, resource)
        } else {
            0
        }
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if is_harvest_item(host, resource.item()) {
            self.storage.insert_at(host, tx, index, resource, amount)
        } else {
            Ok(0)
        }
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if self.can_extract {
            self.storage.extract_at(host, tx, index, resource, amount)
        } else {
            Ok(0)
        }
    }
}

pub(super) fn tool_slot(pos: [i32; 3], can_extract: bool) -> HiveToolSlot {
    HiveToolSlot {
        storage: AttachedItems::single(TOOL.get().expect("registered hive attachment"), Holder::BlockEntity(pos), 64, |_| true),
        can_extract,
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    let block = registrar.block_key(HIVE);
    let hive = registrar.block_entity_type_key("minecraft:beehive");
    let _ = HIVE_TYPE.set((hive, block));
    let shears = registrar.item_key("minecraft:shears");
    let bottle = registrar.item_key("minecraft:glass_bottle");
    let _ = HARVEST_ITEMS.set((shears, bottle));
    let _ = PRODUCTS.set((
        registrar.item_key("minecraft:honeycomb"),
        registrar.item_key("minecraft:honey_bottle"),
    ));
    TOOL.get_or_init(|| register_tool(registrar));
    registrar.block_capability(&ITEMS, &block, |_, at, _, entity, offer| {
        if entity.is_some() && at.side != Some(Direction::Down) {
            offer.offer(|| Box::new(tool_slot(at.pos, false)));
        }
    });
}

pub fn add_blocks(event: &mut BlockEntityTypeAddBlocksEvent<'_>) {
    if let Some((hive, block)) = HIVE_TYPE.get() {
        event.modify(*hive, &[*block]);
    }
}

pub fn harvest(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: [i32; 2],
) -> Option<bool> {
    let source = tool_slot(pos, true);
    let resource = source.resource(host, 0)?;
    if !is_harvest_item(host, resource.item()) {
        return None;
    }
    let cut = is_shears(host, resource.item());
    let &(comb, honey) = PRODUCTS.get()?;
    let (item, amount) = if cut { (comb, 3) } else { (honey, 1) };
    let product = ItemStack::new(item, amount)?;
    let result = ItemResource::of(&product);
    let [x, y, z] = pos;
    let below = level.capability(host, &ITEMS, [x, y - 1, z], Some(Direction::Up));
    let worn = if cut
        && let Some(Tag::Int(maximum)) =
            resource.value(host, &ComponentId::new("minecraft:max_damage")?)
    {
        let mut stack = resource.to_stack(1)?;
        let damage = stack.damage_component().unwrap_or(0) + 1;
        if damage < maximum as u32 {
            stack.set_damage(damage);
            Some(ItemResource::of(&stack))
        } else {
            None
        }
    } else {
        None
    };
    host.transaction(|host, tx| {
        if source.extract_at(host, tx, 0, &resource, 1) != Ok(1) {
            return Err(());
        }
        if let Some(worn) = &worn
            && source.insert_at(host, tx, 0, worn, 1) != Ok(1)
        {
            return Err(());
        }
        let inserted = match &below {
            Some(inventory) => inventory.insert(host, tx, &result, amount).map_err(|_| ())?,
            None => 0,
        };
        let remaining = amount.checked_sub(inserted).ok_or(())?;
        if remaining > 0 {
            let [dx, dz] = if below.is_some() { facing } else { [0, 0] };
            let stack = result.to_stack(remaining).ok_or(())?;
            let spawned = level.spawn_item_with_motion(
                host,
                f64::from(x + dx) + 0.5,
                f64::from(y) - 0.25,
                f64::from(z + dz) + 0.5,
                stack,
                [0.0; 3],
                10,
            );
            if spawned.ok().flatten().is_none() {
                return Err(());
            }
        }

        Ok(())
    })
    .ok()?;
    Some(cut)
}
