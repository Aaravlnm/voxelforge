import * as THREE from 'three';
import {GLTFLoader} from 'three/examples/jsm/loaders/GLTFLoader.js';
import type {WorldUpdate} from "$lib/GameClient";
import * as BufferGeometryUtils from 'three/examples/jsm/utils/BufferGeometryUtils.js';

// This import is a bit strange, but it's the standard way
const _euler = new THREE.Euler(0, 0, 0, 'YXZ');
const PI_2 = Math.PI / 2;
const MAX_BUILD_HEIGHT: number = 50;

export class VoxelRenderer {
    private scene: THREE.Scene;
    private camera: THREE.PerspectiveCamera;
    private renderer: THREE.WebGLRenderer;

    private playerSize = new THREE.Vector3(0.6, 1.8, 0.6);

    private loader: GLTFLoader;
    private assetCache: Map<string, {
        geometry: THREE.BufferGeometry,
        material: THREE.Material | THREE.Material[],
        size: THREE.Vector3,
        bboxCenter: THREE.Vector3,
        baseOffsetY: number,
    }> = new Map();

    private manifestUrl = '/assets/manifest.json';
    private isLoadingComplete = false;

    // --- Controls State ---
    private isLocked = false;
    private moveForward = false;
    private moveBackward = false;
    private moveLeft = false;
    private moveRight = false;
    private moveUp = false; // Space
    private moveDown = false; // Shift
    private moveSpeed = 0.16;
    private clock: THREE.Clock;

    // --- Interaction properties ---
    private raycaster: THREE.Raycaster;
    private groundPlane: THREE.Mesh; // An invisible plane at y=0
    private ghostBlock: THREE.Mesh;
    private placementPosition: {
        logical: THREE.Vector3,
        offset: THREE.Vector3,
        rotation: number,
    };
    private raycastables: THREE.Object3D[] = []; // List of things to click

    // A simple material map for our MVP
    private materials: { [key: string]: THREE.Material };

    // --- NEW --- Group for all placed objects (for collision)
    private placedVoxelsGroup: THREE.Group;

    constructor(private canvas: HTMLCanvasElement | undefined) {
        this.clock = new THREE.Clock();
        
        // --- 1. Scene & Camera ---
        this.scene = new THREE.Scene();
        this.scene.background = new THREE.Color(0x4FC3FF);
        this.camera = new THREE.PerspectiveCamera(
            50, // More "first person" FOV
            window.innerWidth / window.innerHeight,
            0.1,
            1000,
        );
        this.camera.position.set(8, 2, 8); // Start at a reasonable height

        // --- 2. Renderer ---
        this.renderer = new THREE.WebGLRenderer({
            canvas: this.canvas,
            antialias: true,
        });
        this.renderer.setSize(window.innerWidth, window.innerHeight);

        // --- 4. Lights ---
        const ambientLight = new THREE.AmbientLight(0xffffff, 0.8);
        this.scene.add(ambientLight);
        const directionalLight = new THREE.DirectionalLight(0xffffff, 0.7);
        directionalLight.position.set(5, 10, 7.5);
        this.scene.add(directionalLight);

        this.loader = new GLTFLoader();

        // Grid Helper
        const grid = new THREE.GridHelper(500, 500, 0xcccccc, 0xdddddd);
        this.scene.add(grid);

        // --- NEW --- Init the placed voxels group
        this.placedVoxelsGroup = new THREE.Group();
        this.scene.add(this.placedVoxelsGroup);

        // Invisible Ground Plane (for raycasting at y=0)
        this.groundPlane = new THREE.Mesh(
            new THREE.PlaneGeometry(100, 100),
            new THREE.MeshBasicMaterial({ visible: false, side: THREE.DoubleSide })
        );
        this.groundPlane.rotation.x = -Math.PI / 2; // Rotate to be flat
        this.scene.add(this.groundPlane);
        this.raycastables.push(this.groundPlane);
        this.raycastables.push(this.placedVoxelsGroup);

        // Ghost Block (placement preview)
        this.ghostBlock = new THREE.Mesh(
            new THREE.BoxGeometry(1, 1, 1), // Default geometry, will be replaced
            new THREE.MeshBasicMaterial({ color: 0x00ff00, opacity: 0.5, transparent: true })
        );
        this.ghostBlock.visible = false;
        this.scene.add(this.ghostBlock);

        this.materials = {
            ghost: new THREE.MeshBasicMaterial({ color: 0x00ff00, opacity: 0.5, transparent: true }),
            error: new THREE.MeshStandardMaterial({ color: 0xff00ff }),
            // --- NEW --- Red ghost material for invalid placement
            errorGhost: new THREE.MeshBasicMaterial({ color: 0xff0000, opacity: 0.5, transparent: true }),
        };
        this.ghostBlock.material = this.materials.ghost;

        // --- Init Interaction Tools ---
        this.raycaster = new THREE.Raycaster();
        this.placementPosition = {
            logical: new THREE.Vector3(),
            offset: new THREE.Vector3(),
            rotation: 0,
        };

        // --- 7. NEW: Bind Event Listeners ---
        // We bind `this` to ensure methods are called on the class instance
        this.onMouseMove = this.onMouseMove.bind(this);
        this.onPointerLockChange = this.onPointerLockChange.bind(this);
        this.onKeyDown = this.onKeyDown.bind(this);
        this.onKeyUp = this.onKeyUp.bind(this);
        this.onWindowResize = this.onWindowResize.bind(this);

        document.addEventListener('mousemove', this.onMouseMove);
        document.addEventListener('pointerlockchange', this.onPointerLockChange);
        document.addEventListener('keydown', this.onKeyDown);
        document.addEventListener('keyup', this.onKeyUp);

        // --- 8. Handle Window Resizing ---
        window.addEventListener('resize', this.onWindowResize);

        this.loadAssets();

        // --- 9. Start the render loop ---
        this.animate();
    }

    public setInitialPosition(x: number, y: number, z: number) {
        // Set camera to be at "eye level" (playerSize.y / 2) above the safe foot position
        const eyeLevel = y + this.playerSize.y / 2;
        this.camera.position.set(x, eyeLevel, z);
    }

    private onPointerLockChange() {
        if (document.pointerLockElement === this.canvas) {
            this.isLocked = true;
        } else {
            this.isLocked = false;
        }
    }

    // --- Asset Loading Methods ---

    private async loadAssets() {
        try {
            console.log("Fetching asset manifest...");
            const response = await fetch(this.manifestUrl);
            if (!response.ok) throw new Error(`Failed to fetch manifest: ${response.statusText}`);
            const manifest: { [key: string]: string } = await response.json();
            console.log("Parsed Manifest:", manifest);
            console.log("Manifest loaded, loading models...");

            const loadPromises: Promise<void>[] = [];
            for (const [cardType, filePath] of Object.entries(manifest)) {
                console.log(`Attempting to load: ${cardType} -> ${filePath}`);
                if (typeof filePath !== 'string') {
                    console.error(`ERROR: filePath for ${cardType} is NOT a string!`, filePath);
                    continue; // Skip loading this invalid entry
                }
                loadPromises.push(this.loadModel(cardType, filePath));
            }
            await Promise.all(loadPromises);
            this.isLoadingComplete = true;
            console.log("All assets loaded and cached!");
        } catch (error) {
            console.error("Error loading assets:", error);
            // Handle failure - maybe show an error message
        }
    }

    private async loadModel(cardType: string, filePath: string): Promise<void> {
        return new Promise((resolve, reject) => {
            this.loader.load(
                filePath,
                (gltf) => {
                    const geometries: THREE.BufferGeometry[] = [];
                    const materials: THREE.Material[] = [];

                    // Ensure all world matrices are up-to-date
                    gltf.scene.updateMatrixWorld(true);

                    gltf.scene.traverse((child) => {
                        if ((child as THREE.Mesh).isMesh) {
                            const mesh = child as THREE.Mesh;

                            // Clone the geometry and apply the mesh's world transform
                            // This bakes the mesh's position/rotation/scale into the geometry
                            const geom = mesh.geometry.clone();
                            geom.applyMatrix4(mesh.matrixWorld);
                            geometries.push(geom);

                            // Collect materials. This handles both
                            // single material and multi-material (arrays)
                            if (Array.isArray(mesh.material)) {
                                materials.push(...mesh.material);
                            } else {
                                materials.push(mesh.material);
                            }
                        }
                    });

                    if (geometries.length === 0) {
                        console.warn(`GLB for ${cardType} seems empty or lacks geometry.`);
                        reject(new Error(`Invalid GLB structure for ${cardType}`));
                        return;
                    }

                    // Merge all collected geometries into one.
                    // The 'true' argument creates material groups, which is
                    // essential for mapping our 'materials' array.
                    const mergedGeometry = BufferGeometryUtils.mergeGeometries(geometries, true);

                    // We can dispose of the temporary clones
                    geometries.forEach(geom => geom.dispose());

                    if (!mergedGeometry) {
                        console.warn(`GLB for ${cardType} resulted in empty merged geometry.`);
                        reject(new Error(`Failed to merge geometry for ${cardType}`));
                        return;
                    }

                    // Compute bounding box *after* merging
                    mergedGeometry.computeBoundingBox();

                    const bbox = mergedGeometry.boundingBox!;
                    const size = new THREE.Vector3();
                    bbox.getSize(size);

                    // baseOffsetY is now just the min Y of the merged, transformed geometry
                    const baseOffsetY = bbox.min.y;

                    const center = new THREE.Vector3();
                    bbox.getCenter(center);

                    // Cache the single merged geometry and the array of materials
                    this.assetCache.set(cardType, {
                        geometry: mergedGeometry,
                        material: materials, // This will now always be an array
                        size,
                        bboxCenter: center,
                        baseOffsetY,
                    });

                    resolve();
                },
                undefined, // Progress callback
                (error) => {
                    console.error(`Error loading ${cardType} from ${filePath}:`, error);
                    reject(error);
                }
            );
        });
    }

    /** Checks if the playerBox intersects with any world voxels */
    /** Checks if the playerBox intersects with any world voxels */
    private checkVoxelCollisions(checkPos: THREE.Vector3): boolean {
        const tempBox = this.playerBox.clone().translate(checkPos.sub(this.camera.position));

        // --- MODIFIED ---
        // We now loop over the group of placed meshes, not the old 'this.voxels' map
        for (const mesh of this.placedVoxelsGroup.children) {

            // This logic below is identical to your original
            const size: THREE.Vector3 = (mesh.userData as any).voxelSize ? (mesh.userData as any).voxelSize.clone() : new THREE.Vector3(1, 1, 1);

            const voxelBox = new THREE.Box3().setFromCenterAndSize(
                mesh.position.clone(),
                size
            );

            if (tempBox.intersectsBox(voxelBox)) {
                return true; // Collision detected
            }
        }
        return false; // No collision
    }

    private onMouseMove(event: MouseEvent) {
        if (!this.isLocked) return;

        const movementX = event.movementX || 0;
        const movementY = event.movementY || 0;

        _euler.setFromQuaternion(this.camera.quaternion);
        _euler.y -= movementX * 0.002;
        _euler.x -= movementY * 0.002;
        _euler.x = Math.max(-PI_2, Math.min(PI_2, _euler.x)); // Clamp vertical look
        this.camera.quaternion.setFromEuler(_euler);
    }

    private onKeyDown(event: KeyboardEvent) {
        if (!this.isLocked) return;

        switch (event.code) {
            case 'KeyW': this.moveForward = true; break;
            case 'KeyA': this.moveLeft = true; break;
            case 'KeyS': this.moveBackward = true; break;
            case 'KeyD': this.moveRight = true; break;
            case 'Space': this.moveUp = true; break;
            case 'ShiftLeft': this.moveDown = true; break;
        }
    }

    private onKeyUp(event: KeyboardEvent) {
        if (!this.isLocked) return;

        switch (event.code) {
            case 'KeyW': this.moveForward = false; break;
            case 'KeyA': this.moveLeft = false; break;
            case 'KeyS': this.moveBackward = false; break;
            case 'KeyD': this.moveRight = false; break;
            case 'Space': this.moveUp = false; break;
            case 'ShiftLeft': this.moveDown = false; break;
        }
    }

    // --- Public method to lock pointer ---
    public lock() {
        this.canvas.requestPointerLock();
    }

    private animate() {
        requestAnimationFrame(this.animate.bind(this));

        if (this.isLocked) {
            this.updateMovement();
            this.updatePlacementPreview(); // Update preview from camera center
        }

        this.renderer.render(this.scene, this.camera);
    }

    getPlayerFootPosition(): { x: number, y: number, z: number } {
        if (!this.camera) {
            return null;
        }
        // Player's feet are half their height below the camera
        const footPos = this.camera.position.clone().sub(new THREE.Vector3(0, this.playerSize.y / 2, 0));

        // Return the logical (floored) coordinates
        return {
            x: Math.floor(footPos.x),
            y: Math.floor(footPos.y),
            z: Math.floor(footPos.z)
        };
    }

    private updateMovement() {
        const speed = this.moveSpeed; // Base speed
        const velocity = new THREE.Vector3(); // Local velocity for this frame

        if (this.moveForward) velocity.z -= 1; // Modify velocity
        if (this.moveBackward) velocity.z += 1; // Modify velocity
        if (this.moveLeft) velocity.x -= 1; // Modify velocity
        if (this.moveRight) velocity.x += 1;

        // Apply camera rotation (Y-axis only for horizontal movement)
        _euler.setFromQuaternion(this.camera.quaternion, 'YXZ');
        velocity.applyEuler(_euler);

        this.camera.position.x += velocity.x * speed;
        this.camera.position.z += velocity.z * speed;

        let moveY = 0;
        if (this.moveUp) moveY += speed;
        if (this.moveDown) moveY -= speed;

        if (moveY !== 0) {
            // Calculate next position
            const nextY = this.camera.position.y + moveY;
            // Calculate where the feet will be
            const feetY = nextY - this.playerSize.y / 2;

            // Only allow vertical movement if feet are above ground (y=0)
            if (feetY >= 0.0) {
                this.camera.position.y = nextY;
            } else if (moveY < 0) {
                // If moving down *into* the ground, snap to ground
                this.camera.position.y = this.playerSize.y / 2;
            }
            // If moving UP but feet are below ground (stuck?),
            // this will allow the 'Up' (Space) key to move them out.

        } else if (this.camera.position.y < this.playerSize.y / 2) {
            // Failsafe: If player is somehow below ground, snap them up.
            this.camera.position.y = this.playerSize.y / 2;
        }
    }

    private onWindowResize() {
        this.camera.aspect = window.innerWidth / window.innerHeight;
        this.camera.updateProjectionMatrix();
        this.renderer.setSize(window.innerWidth, window.innerHeight);
    }

    // --- Public API ---
    public addVoxel(data: WorldUpdate) { // <-- Use the WorldUpdate type
        const { logical_pos, new_element, offset_x, offset_y, offset_z, rotation_y } = data;
        const { x, y, z } = logical_pos; // Logical grid coordinates

        let mesh: THREE.Mesh;
        const cachedAsset = this.assetCache.get(new_element);

        // --- FIX: Find and remove existing block at this logical (x,y,z) ---
        const logicalPos = new THREE.Vector3(x, y, z);
        const existingBlock = this.placedVoxelsGroup.children.find(child =>
            (child.userData as any).logicalBase?.equals(logicalPos)
        );

        if (existingBlock) {
            this.placedVoxelsGroup.remove(existingBlock);
            // Also remove from raycastables!
            this.raycastables = this.raycastables.filter(obj => obj !== existingBlock);
        }
        // --- END FIX ---

        if (cachedAsset) {
            mesh = new THREE.Mesh(cachedAsset.geometry, cachedAsset.material);

            mesh.position.set(
                x + 0.5 + offset_x,
                y + offset_y,
                z + 0.5 + offset_z
            );
            mesh.rotation.y = rotation_y;

            (mesh.userData as any).voxelSize = cachedAsset.size.clone();

        } else {
            // ... (Fallback logic is fine)
            const geometry = new THREE.BoxGeometry(1, 1, 1);
            mesh = new THREE.Mesh(geometry, this.materials.error);
            mesh.position.set(x + 0.5, y + 0.5, z + 0.5);
            (mesh.userData as any).voxelSize = new THREE.Vector3(1, 1, 1);
        }

        (mesh.userData as any).isVoxel = true;
        (mesh.userData as any).logicalBase = logicalPos; // Store the (x,y,z) key

        mesh.updateWorldMatrix(true, false); // Update matrix *before* getting bbox
        const visualBox = new THREE.Box3().setFromObject(mesh, true);
        (mesh.userData as any).visualTopY = visualBox.max.y;
        (mesh.userData as any).cardType = new_element;

        this.placedVoxelsGroup.add(mesh);
        this.raycastables.push(mesh);
    }

    public updatePlacementPreview() {
        const selectedType = (this.ghostBlock.userData as any).selectedType;
        if (!selectedType) {
            this.ghostBlock.visible = false;
            return;
        }

        const cachedAsset: any = this.assetCache.get(selectedType);
        if (!cachedAsset) {
            this.ghostBlock.visible = false;
            return;
        }

        // Raycast
        this.raycaster.setFromCamera(new THREE.Vector2(0, 0), this.camera);
        // --- FIX: Ensure you raycast against the array, NOT the group ---
        const intersects = this.raycaster.intersectObjects(this.raycastables, true);
        const intersect = intersects[0];

        if (intersect && intersect.distance < 50) { // Increased distance
            const hitPoint = intersect.point;
            const hitObject = intersect.object;
            const hitNormal = intersect.face?.normal.clone();
            const rotationY = 0;

            let logicalX: number, logicalY: number, logicalZ: number;
            let visualX: number, visualY: number, visualZ: number;

            // --- HYBRID PLACEMENT LOGIC ---
            if (hitObject === this.groundPlane) {
                // --- ON GROUND (GRID-BASED) ---
                logicalX = Math.floor(hitPoint.x);
                logicalZ = Math.floor(hitPoint.z);
                logicalY = 0;

                visualX = logicalX + 0.5;
                visualZ = logicalZ + 0.5;
                visualY = logicalY - cachedAsset.baseOffsetY;
            } else if ((hitObject.userData as any).isVoxel) {
                // --- ON AN OBJECT ---
                const objectVisualTopY = (hitObject.userData as any).visualTopY;

                // Transform the normal from local space to world space
                const worldRotation = new THREE.Matrix4();
                worldRotation.extractRotation(hitObject.matrixWorld);
                hitNormal.applyMatrix4(worldRotation).normalize();

                if (hitNormal.y > 0.7) {
                    // --- HIT TOP (FREE-FORM STACKING) ---
                    visualX = hitPoint.x;
                    visualZ = hitPoint.z;
                    visualY = hitPoint.y - cachedAsset.baseOffsetY;

                    logicalX = Math.floor(hitPoint.x);
                    logicalZ = Math.floor(hitPoint.z);
                    logicalY = Math.ceil(objectVisualTopY);

                } else {
                    // --- HIT SIDE (GRID-SNAPPED) ---
                    const adjacentCellPos = hitPoint.clone().add(hitNormal.multiplyScalar(0.5));
                    logicalX = Math.floor(adjacentCellPos.x);
                    logicalZ = Math.floor(adjacentCellPos.z);
                    logicalY = (hitObject.userData as any).logicalBase.y;

                    visualX = logicalX + 0.5;
                    visualZ = logicalZ + 0.5;
                    visualY = logicalY - cachedAsset.baseOffsetY;
                }
            } else {
                this.ghostBlock.visible = false;
                return;
            }
            // --- END LOGIC ---

            this.placementPosition.logical.set(logicalX, logicalY, logicalZ);
            this.placementPosition.offset.set(
                visualX - (logicalX + 0.5),
                visualY - logicalY,
                visualZ - (logicalZ + 0.5)
            );
            this.placementPosition.rotation = rotationY;

            this.ghostBlock.position.set(visualX, visualY, visualZ);
            this.ghostBlock.rotation.y = rotationY;

            const assetHeight = (this.ghostBlock.userData as any).size.y ?? 1.0;

            // 2. Calculate the final top Y-position
            //    (Base position) + (Asset's actual height)
            const final_top_y = (visualY + cachedAsset.baseOffsetY) + assetHeight;

            // 3. Check against the build ceiling
            (this.ghostBlock.userData as any).isValid = final_top_y < MAX_BUILD_HEIGHT;

            this.ghostBlock.material = this.materials.ghost;
            this.ghostBlock.visible = true;

        } else {
            this.ghostBlock.visible = false;
            (this.ghostBlock.userData as any).isValid = false;
        }
    }

    /**
     * Gets the last calculated position for placement.
     * --- MODIFIED --- Returns full data object or null.
     */
    public getPlacementPosition(): {
        logical: THREE.Vector3;
        offset: [number, number, number];
        rotation: number;
    } | null {
        // --- MODIFIED --- Only return a position if it's visible AND valid
        if (!this.ghostBlock.visible || !(this.ghostBlock.userData as any).isValid) {
            return null;
        }
        return {
            logical: this.placementPosition.logical.clone(),
            offset: [
                this.placementPosition.offset.x,
                this.placementPosition.offset.y,
                this.placementPosition.offset.z
            ],
            rotation: this.placementPosition.rotation
        };
    }

    /**
     * --- MODIFIED ---
     * Updates the ghost block to match the selected asset type.
     */
    public updateGhostModel(cardTypeId: string | null) {
        (this.ghostBlock.userData as any).selectedType = cardTypeId;

        if (!cardTypeId) {
            this.ghostBlock.visible = false;
            return;
        }

        const cachedAsset = this.assetCache.get(cardTypeId);
        if (cachedAsset) {
            // Use the actual geometry for the ghost
            this.ghostBlock.geometry.dispose(); // Dispose old geometry
            this.ghostBlock.geometry = cachedAsset.geometry.clone();

            // Use the standard ghost material (it will be swapped to errorGhost if needed)
            if (Array.isArray(cachedAsset.material)) {
                // Create a new array, one ghost material per original material
                // We must .clone() the ghost material for transparency to work correctly
                this.ghostBlock.material = cachedAsset.material.map(() =>
                    this.materials.ghost.clone()
                );
            } else {
                // Fallback (though our new loadModel shouldn't hit this)
                this.ghostBlock.material = this.materials.ghost.clone();
            }

            // Store data on the ghost for preview logic
            (this.ghostBlock.userData as any).baseOffsetY = cachedAsset.baseOffsetY;
            (this.ghostBlock.userData as any).size = cachedAsset.size.clone(); // <-- ADDED

            this.ghostBlock.rotation.set(0, 0, 0);
            this.ghostBlock.visible = this.isLocked;
        } else {
            // Fallback for 1x1 cube
            this.ghostBlock.geometry.dispose();
            this.ghostBlock.geometry = new THREE.BoxGeometry(1, 1, 1);
            this.ghostBlock.material = this.materials.ghost;
            (this.ghostBlock.userData as any).baseOffsetY = -0.5;
            (this.ghostBlock.userData as any).size = new THREE.Vector3(1, 1, 1); // <-- ADDED

            this.ghostBlock.visible = this.isLocked;
            console.warn(`No cached asset for ${cardTypeId}, using 1x1 fallback ghost.`);
        }
    }

    // --- Cleanup method ---
    public destroy() {
        console.log("Destroying VoxelRenderer and removing listeners");

        // Remove all document-level listeners
        document.removeEventListener('mousemove', this.onMouseMove);
        document.removeEventListener('pointerlockchange', this.onPointerLockChange);
        document.removeEventListener('keydown', this.onKeyDown);
        document.removeEventListener('keyup', this.onKeyUp);

        // Remove window listener
        window.removeEventListener('resize', this.onWindowResize);

        // --- Dispose of all three.js resources ---
        Object.values(this.materials).forEach(material => { material.dispose(); });

        // Dispose cached geometries and non-shared materials
        this.assetCache.forEach(asset => {
            asset.geometry.dispose();

            // --- **FIXED** ---
            // Now that asset.material is (or should be) an array, iterate it
            if (Array.isArray(asset.material)) {
                asset.material.forEach(mat => mat.dispose());
            } else {
                // Fallback for any old/single materials
                (asset.material as THREE.Material).dispose();
            }
        });
        this.assetCache.clear();

        for (let i = this.placedVoxelsGroup.children.length - 1; i >= 0; i--) {
            const mesh = this.placedVoxelsGroup.children[i] as THREE.Mesh;
            this.placedVoxelsGroup.remove(mesh);
            // Geometry and materials are cached, so we don't dispose them here
        }

        this.scene.remove(this.placedVoxelsGroup);

        // 3. Dispose of helper objects
        this.scene.remove(this.ghostBlock);
        this.ghostBlock.geometry.dispose();
        // Materials are disposed in the loop above

        this.scene.remove(this.groundPlane);
        this.groundPlane.geometry.dispose();
        // Material disposed in loop

        // 4. Dispose of the grid helper
        const grid = this.scene.getObjectByProperty('type', 'GridHelper');
        if (grid) {
            this.scene.remove(grid);
            (grid as THREE.GridHelper).geometry.dispose();
            ((grid as THREE.GridHelper).material as THREE.Material).dispose();
        }

        // 5. Dispose of the renderer itself
        this.renderer.dispose();
    }
}