use super::*;

#[test]
#[ignore = "requires a native graphics adapter; run explicitly on a local graphics host"]
fn frames_come_back_in_order_without_padding() {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance.request_adapter(&Default::default()).await.unwrap();
        let (device, queue) = adapter.request_device(&Default::default()).await.unwrap();
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // 70 pixels is not a multiple of the copy alignment.
        let size = [70, 66];
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let mut stream = ViewStream::new(&device, format, size).unwrap();
        assert!(stream.take().unwrap().is_none());
        for red in [1., 0.] {
            let [color, _depth] = stream.targets();
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: red,
                            g: 0.,
                            b: 1.,
                            a: 1.,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            assert!(stream.has_room());
            let copy = stream.copy(&mut encoder).unwrap();
            queue.submit(Some(encoder.finish()));
            stream.submitted(copy);
        }
        assert!(!stream.has_room());
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .unwrap();
        for pixel in [[255, 0, 255, 255], [255, 0, 0, 255]] {
            let pixels = stream.take().unwrap().unwrap();
            assert_eq!(pixels.len(), 70 * 66 * 4);
            assert!(pixels.chunks_exact(4).all(|p| p == pixel));
        }
        assert!(stream.take().unwrap().is_none() && stream.has_room());
        assert!(validation.pop().await.is_none());
    });
}
