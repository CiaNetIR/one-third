[... earlier output omitted: 1276 lines, 43616 characters dropped from the start ...]
            if place.length() > 38_000.0 {
                continue;
            }
            let turn = Quat::from_rotation_y(-airport.heading.to_radians() as f32);
            let field = Mat4::from_rotation_translation(turn, place.as_vec3());
            draws.push((ModelId::Airbase as usize, field, &[], 0.0, 1.0));
            draws.extend(props.iter().filter_map(|(name, pose)| {
                let model = MODEL_NAMES.iter().position(|n| n == name)?;
                Some((model, field * *pose, &[][..], 0.0, 1.0))
            }));
        }
        let turned = |model: ModelId, place: DVec3, turn: f32| {
            let shift = (place - camera).as_vec3();
            let pose = Mat4::from_rotation_translation(Quat::from_rotation_y(turn), shift);
            (model as usize, pose, &[][..], 0.0, 1.0)
        };
        let monument = |model: ModelId, place: DVec3| turned(model, place, 0.0);
        for (model, site) in [
            (ModelId::MiladTower, &iran::MILAD),
            (ModelId::AzadiTower, &iran::AZADI),
            (ModelId::Persepolis, &iran::PERSEPOLIS),
        ] {
            let ground = terrain::height(site.north, site.east);
            draws.push(monument(model, DVec3::new(site.east, ground, -site.north)));
        }
        for city in &iran::CITIES {
            let (north, east) = iran::mosque(city);
            let place = DVec3::new(east, terrain::height(north, east), -north);
            if place.distance(camera) < 30_000.0 {
                draws.push(monument(ModelId::Mosque, place));
            }
        }
        // The quay runs from south-east to north-west; its edge is the shore.
        let port = DVec3::new(iran::HARBOUR.east, 0.0, -iran::HARBOUR.north);
        let shore = std::f32::consts::FRAC_PI_4;
        draws.push(turned(ModelId::Harbour, port, shore));
        draws.push(monument(
            ModelId::SpaceStation,
            renderer::world_to_render(space::STATION),
        ));
        draws.extend(frame.draws.iter().map(|draw| {
            let place = (draw.position - camera).as_vec3();
            let matrix = Mat4::from_rotation_translation(draw.rotation, place);
            let still = if draw.tracked { 0.0 } else { 1.0 };
            (
                draw.model as usize,
                matrix,
                &draw.motions[..],
                draw.heat,
                still,
            )
        }));
        for (index, matrix, motions, heat, still) in draws {
            let model = &self.models[index];
            let place = matrix.w_axis.truncate();
            let distance = place.length().max(1.0);
            let angle = model.radius / distance * zoom;
            let seen = globe::bend(place, camera.y);
            let visible = frustum.sees(seen, model.radius) && angle > 0.0006;
            let level = level_for(angle, model.levels);
            let shadow_level = 1.min(model.levels - 1);
            if !visible {
                self.stats.culled += 1;
            }
            for (part_index, part) in model.parts.iter().enumerate() {
                let motion = motions
                    .iter()
                    .find(|(prefix, _)| part.group.starts_with(prefix))
                    .map(|(_, motion)| *motion);
                let pose = match motion {
                    Some(Motion::Hide) => continue,
                    Some(Motion::Turn(angle)) => part.pose * Mat4::from_rotation_x(angle),
                    Some(Motion::Wheel { steer, spin }) => {
                        part.pose * Mat4::from_rotation_y(-steer) * Mat4::from_rotation_x(-spin)
                    }
                    Some(Motion::Leg(angle, lift)) => {
                        Mat4::from_translation(vec3(0.0, lift, 0.0))
                            * part.pose
                            * Mat4::from_rotation_x(angle)
                    }
                    None => part.pose,
                };
                let instance = Instance::new(matrix * pose, [heat, 0.0, 0.0, still]);
                let bin = model.first + part_index;
                if visible && part.level == level {
                    self.bins[0][bin].push(instance);
                }
                if part.kind == MaterialKind::Glass || index == ModelId::Airbase as usize {
                    continue;
                }
                if part.level == 0 && distance < 90.0 {
                    self.bins[1][bin].push(instance);
                }
                if part.level == shadow_level && distance < 2_200.0 {
                    self.bins[2][bin].push(instance);
                }
            }
        }
    }

    /// Sorts trees into meshes and impostor cards.
    ///
    /// Returns the cards of whole groves: key, kind and count.
    fn collect_trees(
        &mut self,
        camera: DVec3,
        frustum: &Frustum,
        cards: &mut [Vec<[f32; 4]>; 3],
    ) -> Vec<((i32, i32), usize, u32)> {
        let mut far = Vec::new();
        let first = ModelId::TreePine as usize;
        if camera.y - self.ground_below(camera) > landscape::TREE_RANGE * 0.8 {
            return far;
        }
        for key in self.streamer.groves(camera) {
            let Some(cell) = self.groves.get(&key) else {
                continue;
            };
            let place = (cell.grove.centre - camera).as_vec3();
            let distance = f64::from(vec3(place.x, 0.0, place.z).length());
            let near = distance < 440.0 + CHUNK * 0.75;
            let radius = CHUNK * 0.75;
            if !near
                && (!frustum.sees(globe::bend(place, camera.y), radius as f32 + 60.0)
                    || self.land.hides(camera, cell.grove.centre, 90.0))
            {
                self.stats.culled += 1;
                continue;
            }
            // Distant forests keep a share of their trees.
            let keep = (1.25 - distance / landscape::TREE_RANGE).clamp(0.22, 1.0);
            for kind in 0..3 {
                let trees = &cell.grove.trees[kind];
                if !near {
                    let range = if kind == 2 {
                        2_600.0
                    } else {
                        landscape::TREE_RANGE
                    };
                    let count = (trees.len() as f64 * keep * self.detail.trees) as u32;
                    if distance < range && count > 0 {
                        far.push((key, kind, count));
                        self.stats.trees += count;
                    }
                    continue;
                }
                let model = &self.models[first + kind];
                for tree in trees {
                    let rel = (tree.position - camera).as_vec3();
                    let d = rel.length();
                    let size = model.radius * tree.scale;
                    let seen = frustum.sees(rel + Vec3::Y * size * 0.5, size);
                    if d > 380.0 && seen {
                        cards[kind].push(tree.packed());
                        self.stats.trees += 1;
                    }
                    if d > 440.0 {
                        continue;
                    }
                    let matrix = Mat4::from_scale_rotation_translation(
                        Vec3::splat(tree.scale),
                        Quat::from_rotation_y(tree.yaw),
                        rel,
                    );
                    // Levels cross-fade with a dither pattern.
                    let fade = |start: f32, end: f32| ((d - start) / (end - start)).clamp(0.0, 1.0);
                    let near_level = fade(75.0, 95.0);
                    for (index, part) in model.parts.iter().enumerate() {
                        let bin = model.first + index;
                        let hidden = match part.level {
                            0 => near_level,
                            1 => fade(380.0, 440.0).max(if d < 75.0 { 1.0 } else { 0.0 }),
                            _ => 1.0,
                        };
                        let instance = Instance::new(matrix, [0.0, hidden, 0.0, 1.0]);
                        if seen && hidden < 1.0 {
                            self.bins[0][bin].push(instance);
                            self.stats.trees += u32::from(part.kind == MaterialKind::Leaf);
                        }
                        if part.level == 1 && d < 330.0 {
                            self.bins[2][bin].push(instance);
                            if d < 60.0 {
                                self.bins[1][bin].push(instance);
                            }
                        }
                    }
                }
            }
        }
        far
    }

    /// Height of the land below the camera, or of the sea.
    fn ground_below(&self, camera: DVec3) -> f64 {
        terrain::height(-camera.z, camera.x).max(0.0)
    }

    /// Districts in view with the number of buildings to draw, and those that
    /// cast shadows close by.
    fn collect_houses(&mut self, camera: DVec3, frustum: &Frustum) -> [Vec<((i32, i32), u32)>; 3] {
        let range = self.detail.cities;
        let mut out = [Vec::new(), Vec::new(), Vec::new()];
        if camera.y - self.ground_below(camera) > range {
            return out;
        }
        for key in self.streamer.districts(camera, range) {
            let Some(district) = self.districts.get(&key).filter(|d| d.count > 0) else {
                continue;
            };
            let corner = DVec3::new(f64::from(key.0), 0.0, f64::from(key.1)) * DISTRICT;
            let middle = f64::from(district.low + district.high) / 2.0;
            let centre = corner + DVec3::new(DISTRICT / 2.0, middle, DISTRICT / 2.0);
            let place = (centre - camera).as_vec3();
            let distance = f64::from(place.length());
            let radius = DISTRICT * 0.75 + f64::from(district.high - district.low) / 2.0;
            if distance < 2_000.0 {
                out[2].push((key, district.count));
                // The middle shadow map reaches only a few streets.
                if distance < radius + 330.0 {
                    out[1].push((key, district.count));
                }
            }
            if distance > range
                || !frustum.sees(globe::bend(place, camera.y), radius as f32)
                || self.land.hides(camera, centre, radius)
            {
                self.stats.culled += 1;
                continue;
            }
            // Far away only the taller buildings stand out from the streets.
            let keep = (1.35 - distance / range).clamp(0.3, 1.0);
            let count = (f64::from(district.count) * keep).ceil() as u32;
            self.stats.houses += count;
            out[0].push((key, count));
        }
        out
    }

    /// Returns the number of draws and of triangles.
    fn draw_houses(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        list: &[((i32, i32), u32)],
    ) -> (u32, u64) {
        let mut done = (0, 0);
        for (key, count) in list {
            let district = self.districts.get(key);
            if let Some(houses) = district.and_then(|d| d.houses.as_ref()) {
                pass.set_vertex_buffer(0, houses.slice(..));
                pass.draw(0..30, 0..*count);
                done.0 += 1;
                done.1 += u64::from(*count) * 10;
            }
        }
        done
    }

    /// Renders one frame into `output`.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn render(&mut self, frame: &Frame, output: &wgpu::TextureView, wait: bool) {
        let (width, height) = self.targets.size;
        let aspect = width as f32 / height as f32;
        let camera = frame.eye.position;
        self.stats = Stats::default();
        if wait {
            self.preload(camera);
        }
        let tiles = self.stream(camera, if wait { usize::MAX } else { 8 });
        let frustum = Frustum::new(&frame.eye, aspect);
        let view = Mat4::from_quat(frame.eye.rotation.inverse());
        let view_proj = projection(frame.eye.fov, aspect) * view;
        let forward = (frame.eye.rotation * Vec3::NEG_Z).as_dvec3();

        for bins in &mut self.bins {
            bins.iter_mut().for_each(Vec::clear);
        }
        self.collect_models(frame, &frustum, 0.95 / (frame.eye.fov * 0.5).tan() * 0.55);
        let mut cards: [Vec<[f32; 4]>; 3] = Default::default();
        let far_groves = self.collect_trees(camera, &frustum, &mut cards);
        let [mut houses, close, around] = self.collect_houses(camera, &frustum);
        let shading_houses = [Vec::new(), close, around];
        let [pines, oaks, shrubs] = &cards;
        let card_ranges = [
            0..pines.len() as u32,
            pines.len() as u32..(pines.len() + oaks.len()) as u32,
            (pines.len() + oaks.len()) as u32..(pines.len() + oaks.len() + shrubs.len()) as u32,
        ];
        self.card_stream
            .write(&self.device, &self.queue, &cards.concat());

        // One instance range per part and list.
        let mut ranges: [Vec<(usize, usize, std::ops::Range<u32>)>; 3] = Default::default();
        for list in 0..3 {
            let mut packed = Vec::new();
            for (model_index, model) in self.models.iter().enumerate() {
                for part in 0..model.parts.len() {
                    let bin = &self.bins[list][model.first + part];
                    if !bin.is_empty() {
                        let start = packed.len() as u32;
                        packed.extend_from_slice(bin);
                        ranges[list].push((model_index, part, start..packed.len() as u32));
                    }
                }
            }
            self.instances[list].write(&self.device, &self.queue, &packed);
        }

        // Near scenery first: what it hides is then never shaded.
        let away = |east: f64, south: f64| (east - camera.x).hypot(south - camera.z);
        houses.sort_by_key(|((x, z), _)| {
            let middle = |index: i32| (f64::from(index) + 0.5) * DISTRICT;
            away(middle(*x), middle(*z)) as i64
        });
        let mut tiles = tiles;
        tiles.sort_by_key(|key| {
            let (corner, half) = (key.corner(), f64::from(key.span()) / 2.0);
            (away(corner.x + half, corner.z + half) - half) as i64
        });
        // Terrain tiles in view and not behind a ridge.
        let mut visible = Vec::new();
        let mut offsets = Vec::new();
        for key in tiles {
            let Some(tile) = self.tiles.get(&key) else {
                continue;
            };
            let corner = (key.corner() - camera).as_vec3();
            let size = key.span();
            let low = corner + vec3(0.0, tile.low, 0.0);
            let high = corner + vec3(size, tile.high, size);
            let centre = key.corner()
                + DVec3::new(
                    f64::from(size) / 2.0,
                    f64::from(tile.high),
                    f64::from(size) / 2.0,
                );
            let sunk = bent_box(low, high, camera.y);
            let hidden = tile.high < -45.0
                || !frustum.sees_box(sunk.0, sunk.1)
                || self.land.hides(camera, centre, f64::from(size) * 0.7);
            if hidden {
                self.stats.culled += 1;
                continue;
            }
            offsets.push([corner.x, corner.y, corner.z, key.step()]);
            visible.push(key);
        }
        self.stats.tiles = visible.len() as u32;
        self.tile_stream.write(&self.device, &self.queue, &offsets);

        // District of the camera, and the camera inside it.
        let district = (camera / DISTRICT).floor();
        let inside = camera - district * DISTRICT;
        let cell = [
            district.x as f32,
            district.z as f32,
            inside.x as f32,
            inside.z as f32,
        ];
        let position = camera.as_vec3();

        // Shadows: the subject, its surroundings, and the airfield.
        let subject = if frame.subject.distance(camera) < 80.0 {
            frame.subject
        } else {
            camera + forward * 14.0
        };
        let matrices = [
            (subject, (17.0, 60.0)),
            (camera + forward * 95.0, (130.0, 400.0)),
            (camera + forward * 640.0, (900.0, 1_500.0)),
        ]
        .map(|(centre, extent)| cascade(self.sun, centre, camera, extent, self.detail.shadows));
        for (matrix, (buffer, _)) in matrices.iter().zip(&self.cascades) {
            let m = matrix.to_cols_array_2d();
            let place = [0.0, position.y, 0.0, 0.0];
            self.queue.write_buffer(
                buffer,
                0,
                bytemuck::cast_slice(&[m[0], m[1], m[2], m[3], cell, place]),
            );
        }

        let (previous, last_camera) = self.previous.unwrap_or((view_proj, camera));
        self.previous = Some((view_proj, camera));
        let mut flashes = frame.flashes.clone();
        flashes.sort_by(|a, b| b.color.length().total_cmp(&a.color.length()));
        let flash = |i: usize| flashes.get(i).copied().unwrap_or_default();
        let sun_color = self.sky.sun_color;
        let globals = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            prev_view_proj: previous.to_cols_array_2d(),
            shadow: matrices.map(|m| m.to_cols_array_2d()),
            camera: position.extend((frame.time % 3_600.0) as f32).to_array(),
            sun: self.sun.extend(frame.exposure).to_array(),
            sun_color: sun_color.extend(0.545).to_array(),
            size: [
                width as f32,
                height as f32,
                1.0 / width as f32,
                1.0 / height as f32,
            ],
            lens: [frame.focus.0, frame.focus.1, frame.shutter, NEAR],
            moved: (camera - last_camera)
                .as_vec3()
                .extend(frame.warp.clamp(0.0, 1.0))
                .to_array(),
            light: std::array::from_fn(|i| {
                let f = flash(i);
                (f.position - camera).as_vec3().extend(f.radius).to_array()
            }),
            light_color: std::array::from_fn(|i| flash(i).color.extend(0.0).to_array()),
            sh: self.sky.harmonics,
            space: [
                smooth(camera.y, 18_000.0, 90_000.0),
                (globe::RADIUS / (globe::RADIUS + camera.y.max(0.0))).acos() as f32,
                smooth(camera.y, 7_000.0, 15_000.0),
                self.ground_below(camera) as f32,
            ],
            wrap: [
                camera.x.rem_euclid(8_192.0) as f32,
                camera.z.rem_euclid(8_192.0) as f32,
                0.0,
                0.0,
            ],
            window: [
                self.land.near.centre.0 as f32,
                self.land.near.centre.1 as f32,
                (1.0 / WINDOW) as f32,
                // Phones draw clouds and occlusion with fewer samples.
                if self.detail == Detail::PHONE {
                    1.0
                } else {
                    0.0
                },
            ],
            field: {
                let airport = iran::nearest_airport(-camera.z, camera.x);
                let (sin, cos) = airport.heading.to_radians().sin_cos();
                [
                    (airport.east - camera.x) as f32,
                    (-airport.north - camera.z) as f32,
                    sin as f32,
                    cos as f32,
                ]
            },
            cell,
        };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let streams: Vec<[[f32; 4]; 5]> = frame
            .streams
            .iter()
            .map(|s| {
                let place = (s.position - camera).as_vec3();
                let i = Instance::new(Mat4::from_rotation_translation(s.rotation, place), s.shape);
                [i.rows[0], i.rows[1], i.rows[2], s.shape, s.state]
            })
            .collect();
        self.plume_stream.write(&self.device, &self.queue, &streams);
        self.sprite_stream
            .write(&self.device, &self.queue, &frame.sprites);
        self.ink_stream
            .write(&self.device, &self.queue, frame.overlay.vertices());
        let screen = |w: u32, h: u32| [w as f32, h as f32, 0.0, 0.0];
        self.queue.write_buffer(
            &self.screens[0].0,
            0,
            bytemuck::cast_slice(&screen(width, height)),
        );
        self.queue.write_buffer(
            &self.screens[1].0,
            0,
            bytemuck::cast_slice(&screen(PANEL_SIZE.0, PANEL_SIZE.1)),
        );

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if let Some(panels) = &frame.panels {
            self.panel_stream
                .write(&self.device, &self.queue, panels.vertices());
            let mut pass = begin(&mut encoder, &self.panel_view, Some(wgpu::Color::BLACK));
            self.draw_ink(
                &mut pass,
                &self.pipelines.panels,
                1,
                &self.panel_stream,
                panels,
            );
        }

        for (index, layer) in self.shadow_layers.iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                depth_stencil_attachment: Some(depth_attachment(layer, 1.0)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.cascades[index].1, &[]);
            let list = if index == 0 { 1 } else { 2 };
            pass.set_vertex_buffer(1, self.instances[list].slice());
            for (model, part, range) in &ranges[list] {
                let part = &self.models[*model].parts[*part];
                let masked = matches!(part.kind, MaterialKind::Leaf);
                pass.set_pipeline(if masked {
                    &self.pipelines.shadow_masked
                } else {
                    &self.pipelines.shadow
                });
                self.stats.triangles += self.draw_part(&mut pass, part, range.clone(), 1);
                self.stats.draws += 1;
            }
            if !shading_houses[index].is_empty() {
                pass.set_pipeline(&self.pipelines.city_shadow);
                let (draws, triangles) = self.draw_houses(&mut pass, &shading_houses[index]);
                self.stats.draws += draws;
                self.stats.triangles += triangles;
            }
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.scene_ms,
                    depth_slice: None,
                    resolve_target: Some(&self.targets.scene),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(depth_attachment(&self.targets.depth_ms, 0.0)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.globals_group, &[]);
            pass.set_bind_group(1, &self.shadow_group, &[]);
            pass.set_vertex_buffer(1, self.instances[0].slice());
            for (model, part, range) in &ranges[0] {
                let part = &self.models[*model].parts[*part];
                let set = match part.kind {
                    MaterialKind::Glass | MaterialKind::Impostor => continue,
                    MaterialKind::Leaf => &self.pipelines.masked,
                    _ => &self.pipelines.solid,
                };
                pass.set_pipeline(&set[usize::from(part.double_sided)]);
                self.stats.triangles += self.draw_part(&mut pass, part, range.clone(), 2);
                self.stats.draws += 1;
            }
            // Trees as cards: near ones from this frame, far ones per grove.
            pass.set_pipeline(&self.pipelines.impostor);
            let first = ModelId::TreePine as usize;
            let card = |kind: usize| {
                self.models[first + kind]
                    .parts
                    .iter()
                    .find(|part| part.kind == MaterialKind::Impostor)
            };
            for (kind, range) in card_ranges.into_iter().enumerate() {
                if let (Some(part), false) = (card(kind), range.is_empty()) {
                    pass.set_vertex_buffer(1, self.card_stream.slice());
                    self.stats.triangles += self.draw_part(&mut pass, part, range, 2);
                    self.stats.draws += 1;
                }
            }
            for (key, kind, count) in far_groves {
                let buffer = self.groves.get(&key).and_then(|g| g.cards[kind].as_ref());
                if let (Some(part), Some(buffer)) = (card(kind), buffer) {
                    pass.set_vertex_buffer(1, buffer.slice(..));
                    self.stats.triangles += self.draw_part(&mut pass, part, 0..count, 2);
                    self.stats.draws += 1;
                }
            }
            if !visible.is_empty() {
                pass.set_pipeline(&self.pipelines.terrain);
                pass.set_vertex_buffer(1, self.tile_stream.slice());
                pass.set_index_buffer(self.tile_indices.0.slice(..), wgpu::IndexFormat::Uint32);
                for (index, key) in visible.iter().enumerate() {
                    pass.set_vertex_buffer(0, self.tiles[key].vertices.slice(..));
                    let index = index as u32;
                    pass.draw_indexed(0..self.tile_indices.1, 0, index..index + 1);
                    self.stats.triangles += u64::from(self.tile_indices.1 / 3);
                    self.stats.draws += 1;
                }
            }
            if !houses.is_empty() {
                pass.set_pipeline(&self.pipelines.city);
                let (draws, triangles) = self.draw_houses(&mut pass, &houses);
                self.stats.draws += draws;
                self.stats.triangles += triangles;
            }
            pass.set_pipeline(&self.pipelines.ocean);
            pass.set_index_buffer(self.sea_indices.0.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.sea_indices.1, 0, 0..1);
            pass.set_pipeline(&self.pipelines.sky);
            pass.draw(0..3, 0..1);
            self.stats.draws += 2;
            self.stats.triangles += u64::from(self.sea_indices.1 / 3);
        }

        let t = &self.targets;
        let p = &self.pipelines;
        self.fullscreen(&mut encoder, &t.occlusion, &p.ssao, &t.ssao_group);
        self.fullscreen(&mut encoder, &t.clouds, &p.clouds, &t.depth_group);
        self.fullscreen(&mut encoder, &t.composed, &p.compose, &t.compose_group);

        {
            let mut pass = begin(&mut encoder, &t.composed, None);
            pass.set_bind_group(0, &self.globals_group, &[]);
            let stream_count = streams.len() as u32;
            // Plumes first: canopy glass and smoke are usually in front.
            if stream_count > 0 {
                pass.set_pipeline(&p.plume);
                pass.set_bind_group(1, &t.depth_group, &[]);
                pass.set_vertex_buffer(0, self.plume_stream.slice());
                pass.draw(0..36, 0..stream_count);
            }
            pass.set_pipeline(&p.glass);
            pass.set_bind_group(1, &self.shadow_group, &[]);
            pass.set_bind_group(3, &t.depth_group, &[]);
            pass.set_vertex_buffer(1, self.instances[0].slice());
            for (model, part, range) in &ranges[0] {
                let part = &self.models[*model].parts[*part];
                if part.kind == MaterialKind::Glass {
                    self.draw_part(&mut pass, part, range.clone(), 2);
                }
            }
            if !frame.sprites.is_empty() {
                pass.set_pipeline(&p.sprites);
                pass.set_bind_group(1, &t.depth_group, &[]);
                pass.set_vertex_buffer(0, self.sprite_stream.slice());
                pass.draw(0..6, 0..frame.sprites.len() as u32);
            }
        }
        {
            let mut pass = begin(&mut encoder, &t.haze, Some(wgpu::Color::TRANSPARENT));
            if !streams.is_empty() {
                pass.set_bind_group(0, &self.globals_group, &[]);
                pass.set_pipeline(&p.haze);
                pass.set_bind_group(1, &t.depth_group, &[]);
                pass.set_vertex_buffer(0, self.plume_stream.slice());
                for (index, stream) in frame.streams.iter().enumerate() {
                    if stream.state[2] < 0.5 {
                        let index = index as u32;
                        pass.draw(0..36, index..index + 1);
                    }
                }
            }
        }
        self.fullscreen(&mut encoder, &t.lens, &p.lens, &t.lens_group);
        for (view, group) in t.bloom.iter().zip(&t.down_groups) {
            self.fullscreen(&mut encoder, view, &p.down, group);
        }
        for level in (0..BLOOM_LEVELS - 1).rev() {
            let mut pass = begin(&mut encoder, &t.bloom[level], None);
            pass.set_blend_constant(wgpu::Color {
                r: 0.72,
                g: 0.72,
                b: 0.72,
                a: 0.72,
            });
            pass.set_bind_group(0, &self.globals_group, &[]);
            pass.set_pipeline(&p.up);
            pass.set_bind_group(1, &t.up_groups[level], &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = begin(&mut encoder, output, Some(wgpu::Color::BLACK));
            pass.set_bind_group(0, &self.globals_group, &[]);
            pass.set_pipeline(&p.grade);
            pass.set_bind_group(1, &t.grade_group, &[]);
            pass.draw(0..3, 0..1);
            self.draw_ink(&mut pass, &p.overlay, 0, &self.ink_stream, &frame.overlay);
        }
        self.queue.submit([encoder.finish()]);
    }

    fn fullscreen(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        pipeline: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
    ) {
        let mut pass = begin(encoder, view, Some(wgpu::Color::BLACK));
        pass.set_bind_group(0, &self.globals_group, &[]);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn draw_ink(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        screen: usize,
        stream: &Stream,
        canvas: &Canvas,
    ) {
        let vertices: &[Ink] = canvas.vertices();
        if !vertices.is_empty() {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.screens[screen].1, &[]);
            pass.set_vertex_buffer(0, stream.slice());
            pass.draw(0..vertices.len() as u32, 0..1);
        }
    }

    fn draw_part(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        part: &GpuPart,
        range: std::ops::Range<u32>,
        slot: u32,
    ) -> u64 {
        pass.set_bind_group(slot, &part.material, &[]);
        pass.set_vertex_buffer(0, part.vertices.slice(..));
        pass.set_index_buffer(part.indices.slice(..), wgpu::IndexFormat::Uint32);
        let instances = u64::from(range.end - range.start);
        pass.draw_indexed(0..part.count, 0, range);
        u64::from(part.count / 3) * instances
    }
}

/// Where the airbase model of the island stands, in the render frame.
#[cfg(not(target_os = "ios"))]
pub(crate) fn airbase_position() -> DVec3 {
    use simulation::terrain::airbase;
    DVec3::new(airbase::EAST, airbase::ELEVATION, -airbase::NORTH)
}

/// Smooth step from 0 to 1.
fn smooth(v: f64, start: f64, end: f64) -> f32 {
    let t = ((v - start) / (end - start)).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t)) as f32
}

/// Box around a tile before and after the ground bends.
fn bent_box(low: Vec3, high: Vec3, altitude: f64) -> (Vec3, Vec3) {
    let (mut a, mut b) = (low, high);
    for i in 0..8 {
        let pick = |bit: usize, l: f32, h: f32| if i & bit == 0 { l } else { h };
        let corner = vec3(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        );
        let p = globe::bend(corner, altitude);
        (a, b) = (a.min(p), b.max(p));
    }
    (a, b)
}

/// Triangles of the polar grid of the sea; see `ocean.wgsl`.
fn sea_indices() -> Vec<u32> {
    (0..230_u32)
        .flat_map(|ring| (0..320_u32).map(move |sector| ring * 321 + sector))
        .flat_map(|i| [i, i + 321, i + 1, i + 1, i + 321, i + 322])
        .collect()
}

fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    clear: Option<wgpu::Color>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

fn depth_attachment(
    view: &wgpu::TextureView,
    clear: f32,
) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(clear),
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}

/// Slopes of the green and blue noise, so that relief needs one read, not four.
fn noise_slopes(noise: &[u8]) -> Vec<u8> {
    let side = NOISE_SIZE as usize;
    let at =
        |x: usize, y: usize, c: usize| f32::from(noise[((y % side) * side + x % side) * 4 + c]);
    let mut out = Vec::with_capacity(noise.len());
    for y in 0..side {
        for x in 0..side {
            for c in [1, 2] {
                let across = at(x + 4, y, c) - at(x + side - 4, y, c);
                let down = at(x, y + 4, c) - at(x, y + side - 4, c);
                out.extend([across, down].map(|d| (127.5 + d).round().clamp(0.0, 255.0) as u8));
            }
        }
    }
    out
}

/// Mip levels of the tiling noise, by box filter.
fn mip_noise(base: Vec<u8>) -> Vec<Vec<u8>> {
    let mut levels = vec![base];
    let mut n = NOISE_SIZE as usize;
    while n > 1 {
        let source = levels.last().expect("the chain starts with the base level");
        let half = n / 2;
        let mut next = vec![0_u8; half * half * 4];
        for y in 0..half {
            for x in 0..half {
                for c in 0..4 {
                    let at = |dx, dy| u32::from(source[((y * 2 + dy) * n + x * 2 + dx) * 4 + c]);
                    let sum = at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1);
                    next[(y * half + x) * 4 + c] = ((sum + 2) / 4) as u8;
                }
            }
        }
        levels.push(next);
        n = half;
    }
    levels
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    model: Model,
    first: usize,
    (blank, straight, live): (
        &wgpu::TextureView,
        &wgpu::TextureView,
        Option<&wgpu::TextureView>,
    ),
) -> GpuModel {
    let views: Vec<_> = model
        .pictures
        .iter()
        .map(|picture| gpu::picture(device, queue, picture))
        .collect();
    let materials: Vec<wgpu::BindGroup> = model
        .materials
        .iter()
        .map(|m| {
            // The live displays replace the painted ones in the cockpit.
            let screen = live.filter(|_| m.name.starts_with("display"));
            let strength = if screen.is_some() { 1.5 } else { 1.0 };
            let emissive = if screen.is_some() {
                [1.0; 3]
            } else {
                m.emissive
            };
            let uniform = [
                m.base,
                [emissive[0], emissive[1], emissive[2], strength],
                [m.metallic, m.roughness, m.cutoff, m.kind as u8 as f32],
            ];
            let buffer = gpu::buffer(device, &uniform, wgpu::BufferUsages::UNIFORM);
            let pick = |index: Option<usize>, other| index.map_or(other, |i| &views[i]);
            gpu::bind_group(
                device,
                layout,
                &[
                    buffer.as_entire_binding(),
                    wgpu::BindingResource::TextureView(pick(m.albedo, blank)),
                    wgpu::BindingResource::TextureView(pick(m.orm, blank)),
                    wgpu::BindingResource::TextureView(pick(m.normal, straight)),
                    wgpu::BindingResource::TextureView(screen.unwrap_or(pick(m.glow, blank))),
                ],
            )
        })
        .collect();
    let parts = model
        .parts
        .into_iter()
        .map(|part| {
            let material = &model.materials[part.material];
            GpuPart {
                group: part.group,
                level: part.level,
                pose: part.pose,
                vertices: gpu::buffer(device, &part.vertices, wgpu::BufferUsages::VERTEX),
                indices: gpu::buffer(device, &part.indices, wgpu::BufferUsages::INDEX),
                count: part.indices.len() as u32,
                material: materials[part.material].clone(),
                kind: material.kind,
                double_sided: material.double_sided,
            }
        })
        .collect();
    GpuModel {
        parts,
        first,
        radius: model.radius,
        levels: model.levels,
        places: model.places,
    }
}

/// Rotation that turns +Z towards a direction.
pub(crate) fn along(direction: Vec3) -> Quat {
    let z = direction.normalize_or(Vec3::Z);
    let x = if z.y.abs() < 0.95 { Vec3::Y } else { Vec3::X }
        .cross(z)
        .normalize();
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shader_is_valid() {
        for (name, parts) in sources() {
            let source = parts.concat();
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(&source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(&source)));
        }
    }

    #[test]
    fn the_ground_shader_knows_the_cities() {
        let source = include_str!("shaders/terrain.wgsl");
        for c in &iran::CITIES {
            let line = format!(
                "vec4f({:.1}, {:.1}, {:.1}, {:.1})",
                c.east, -c.north, c.half_east, c.half_north
            );
            assert!(source.contains(&line), "{}: {line}", c.name);
        }
        let count = format!("CITY_COUNT = {};", iran::CITIES.len());
        assert!(source.contains(&count));
    }

    #[test]
    fn depth_is_one_at_the_near_plane_and_falls_with_distance() {
        let matrix = projection(1.0, 1.6);
        let depth = |z: f32| matrix.project_point3(vec3(0.0, 0.0, -z)).z;
        assert!((depth(NEAR) - 1.0).abs() < 1e-5);
        assert!(depth(10.0) > depth(1_000.0) && depth(100_000.0) > 0.0);
    }

    #[test]
    fn the_frustum_culls_what_is_behind_and_beside_the_camera() {
        let eye = Eye {
            position: DVec3::ZERO,
            rotation: Quat::IDENTITY,
            fov: 1.0,
        };
        let frustum = Frustum::new(&eye, 1.6);
        assert!(frustum.sees(vec3(0.0, 0.0, -50.0), 1.0));
        assert!(!frustum.sees(vec3(0.0, 0.0, 50.0), 1.0));
        assert!(!frustum.sees(vec3(90.0, 0.0, -20.0), 1.0));
        assert!(frustum.sees_box(vec3(-9.0, -9.0, -9.0), vec3(9.0, 9.0, 9.0)));
        assert!(!frustum.sees_box(vec3(-9.0, -9.0, 5.0), vec3(9.0, 9.0, 9.0)));
    }

    #[test]
    fn detail_falls_with_distance() {
        assert_eq!(level_for(0.5, 3), 0);
        assert_eq!(level_for(0.03, 3), 1);
        assert_eq!(level_for(0.002, 3), 2);
        assert_eq!(level_for(0.002, 1), 0);
    }

    #[test]
    fn cascades_centre_on_their_subject() {
        let sun = vec3(0.6, 0.5, -0.6).normalize();
        let camera = DVec3::new(1_000.0, 200.0, -3_000.0);
        let centre = camera + DVec3::new(5.0, -3.0, 8.0);
        let matrix = cascade(sun, centre, camera, (20.0, 60.0), 3_072);
        let p = matrix.transform_point3((centre - camera).as_vec3());
        assert!(p.x.abs() < 0.01 && p.y.abs() < 0.01 && (p.z - 0.5).abs() < 0.01);
        // Points nearer the sun are nearer in the map.
        let above = matrix.transform_point3((centre - camera).as_vec3() + sun * 10.0);
        assert!(above.z < p.z);
    }
}
