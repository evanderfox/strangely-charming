//! Delayed, supported fire patches after a Roof Jumper detonates.
use mod_api::*;
#[derive(Default)]
pub struct Fires(std::sync::Mutex<Vec<[f64;3]>>);
impl Fires {
    pub fn observe(&self,h:&dyn ServerHost,e:&ExplosionDetonateEvent<'_>) {
        if e.dimension!=crate::LEVEL{return;}
        let Some(l)=h.level(e.dimension)else{return};
        let p=e.center;
        if l.entities_in(h,[p[0]-4.,p[1]-4.,p[2]-4.],[p[0]+4.,p[1]+4.,p[2]+4.]).unwrap_or_default().iter()
            .any(|e|e.tags(h).is_some_and(|tags| tags.contains(crate::roof_jumper::MARKER))) {
            self.0.lock().unwrap().push(p);
        }
    }
    pub fn tick(&self,h:&mut dyn ServerHost) {
        let blasts=std::mem::take(&mut *self.0.lock().unwrap());
        let (Some(l),Some(asphalt),Some(fire))=(h.level(crate::LEVEL),h.block_state_id("strangely_charming:asphalt"),h.block_state_id("minecraft:fire[age=0]"))else{return};
        let flags=BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS;
        for p in blasts {
            let [x,y,z]=p.map(|v|v.floor()as i32);
            for dx in -4i32..=4 {for dz in -4i32..=4 {
                if dx*dx+dz*dz>20 || crate::regions::hash(y as i64,x+dx,z+dz)%3!=0 {continue;}
                for dy in (-6..=3).rev() {
                    let q=[x+dx,y+dy,z+dz];
                    let above=[q[0],q[1]+1,q[2]];
                    let Some(b)=l.block(h,q)else{continue};
                    // Do not replace containers, water, fragile decor, or the air floor
                    // of a sewer. Only the city's ordinary solid building materials burn.
                    let id=b.id(h).owned_id();
                    if !(id.ends_with("bricks")||id.ends_with("terracotta")||matches!(id.as_str(),"minecraft:stone"|"minecraft:deepslate"|"minecraft:coarse_dirt"|"minecraft:dirt"|"minecraft:gravel"|"strangely_charming:asphalt"|"strangely_charming:painted_asphalt")){continue;}
                    if l.block(h,above).is_some_and(|b|b.id(h).owned_id()=="minecraft:air") {
                        let _=l.set_block(h,q,asphalt,flags);
                        let _=l.set_block(h,above,fire,flags);
                        break;
                    }
                }
            }}
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};
