# Networks for the portrait tools

They are built into the program and run only on your own computer.

| File | Purpose | Source | License |
|---|---|---|---|
| `yunet.onnx` | find eyes, nose and mouth | [OpenCV Zoo, YuNet 2023mar](https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet) | MIT |
| `pphumanseg.onnx` | cut out people | [OpenCV Zoo, PP-HumanSeg 2023mar](https://github.com/opencv/opencv_zoo/tree/main/models/human_segmentation_pphumanseg) | Apache 2.0 |
| `u2netp.onnx` | cut out animals and objects | [U²-Net](https://github.com/xuebinqin/U-2-Net), as ONNX from [rembg](https://github.com/danielgatis/rembg) | Apache 2.0 |
