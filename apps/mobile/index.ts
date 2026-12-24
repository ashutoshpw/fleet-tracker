import { registerRootComponent } from 'expo';

// Defines the background location task. Must load before the app registers,
// because Android may start the JS runtime headless just to run the task.
import './src/tracking/task';
import App from './src/App';

registerRootComponent(App);
