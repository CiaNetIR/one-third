// iOS host: one full-screen Metal view, touches, the frame clock and sound.
@import AVFAudio;
@import QuartzCore;
@import UIKit;
#import "air_dominion.h"

@interface GameView : UIView
@end

@implementation GameView
+ (Class)layerClass {
    return CAMetalLayer.class;
}
@end

@interface GameController : UIViewController
@end

@implementation GameController {
    Game *_game;
    CADisplayLink *_clock;
    CFTimeInterval _last;
    AVAudioEngine *_engine;
    UILabel *_label;
    BOOL _ready;
}

- (void)loadView {
    self.view = [[GameView alloc] initWithFrame:UIScreen.mainScreen.bounds];
    self.view.multipleTouchEnabled = YES;
    self.view.backgroundColor = [UIColor colorWithRed:0.02 green:0.035 blue:0.06 alpha:1];
    self.view.contentScaleFactor = UIScreen.mainScreen.nativeScale;
}

- (void)viewDidLoad {
    [super viewDidLoad];
    _label = [[UILabel alloc] initWithFrame:self.view.bounds];
    _label.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    _label.textAlignment = NSTextAlignmentCenter;
    _label.numberOfLines = 0;
    _label.textColor = UIColor.whiteColor;
    _label.font = [UIFont monospacedSystemFontOfSize:20 weight:UIFontWeightMedium];
    _label.text = @"AIR DOMINION\nLOADING...";
    [self.view addSubview:_label];

    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(leave) name:UIApplicationWillResignActiveNotification object:nil];
    [center addObserver:self selector:@selector(enter) name:UIApplicationDidBecomeActiveNotification object:nil];
    [center addObserver:self selector:@selector(playSound) name:AVAudioEngineConfigurationChangeNotification object:nil];
    [center addObserver:self selector:@selector(interrupted:) name:AVAudioSessionInterruptionNotification object:nil];
    [center addObserver:self selector:@selector(playSound) name:AVAudioSessionMediaServicesWereResetNotification object:nil];
}

- (BOOL)prefersStatusBarHidden {
    return YES;
}

- (BOOL)prefersHomeIndicatorAutoHidden {
    return YES;
}

// A swipe from an edge first shows the system bar, so thumbs do not leave the game.
- (UIRectEdge)preferredScreenEdgesDeferringSystemGestures {
    return UIRectEdgeAll;
}

- (UIInterfaceOrientationMask)supportedInterfaceOrientations {
    return UIInterfaceOrientationMaskLandscape;
}

- (void)viewSafeAreaInsetsDidChange {
    [super viewSafeAreaInsetsDidChange];
    [self.view setNeedsLayout];
}

- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    CGSize size = self.view.bounds.size;
    // The window can be upright for a moment during launch.
    if (size.width < size.height) {
        return;
    }
    CGFloat scale = self.view.contentScaleFactor;
    UIEdgeInsets safe = self.view.safeAreaInsets;
    uint32_t width = (uint32_t)lround(size.width * scale);
    uint32_t height = (uint32_t)lround(size.height * scale);
    if (_game) {
        game_resize(_game, width, height, safe.left * scale, safe.right * scale);
        game_safe_edges(_game, safe.top * scale, safe.bottom * scale);
        return;
    }
    NSString *assets = [NSBundle.mainBundle.resourcePath stringByAppendingPathComponent:@"assets"];
    setenv("AIR_DOMINION_ASSETS", assets.fileSystemRepresentation, 1);
    AVAudioSession *session = AVAudioSession.sharedInstance;
    [session setCategory:AVAudioSessionCategoryPlayback withOptions:AVAudioSessionCategoryOptionMixWithOthers error:nil];
    [session setPreferredIOBufferDuration:0.02 error:nil];
    [session setActive:YES error:nil];
    double rate = session.sampleRate > 0 ? session.sampleRate : 48000;
    _game = game_open((__bridge void *)self.view.layer, width, height, safe.left * scale, safe.right * scale, (float)rate);
    game_safe_edges(_game, safe.top * scale, safe.bottom * scale);
    [self openSound:rate];
    _clock = [CADisplayLink displayLinkWithTarget:self selector:@selector(frame:)];
    _clock.preferredFrameRateRange = CAFrameRateRangeMake(30, 60, 60);
    [_clock addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    _clock.paused = UIApplication.sharedApplication.applicationState == UIApplicationStateBackground;
}

- (void)openSound:(double)rate {
    Sound *sound = game_sound_open(_game);
    AVAudioFormat *format = [[AVAudioFormat alloc] initStandardFormatWithSampleRate:rate channels:2];
    if (!sound || !format) {
        return;
    }
    AVAudioSourceNode *source = [[AVAudioSourceNode alloc]
        initWithFormat:format
           renderBlock:^OSStatus(BOOL *silence, const AudioTimeStamp *time, AVAudioFrameCount frames, AudioBufferList *output) {
               if (output->mNumberBuffers < 2) {
                   *silence = YES;
                   return noErr;
               }
               game_sound(sound, output->mBuffers[0].mData, output->mBuffers[1].mData, frames);
               return noErr;
           }];
    _engine = [AVAudioEngine new];
    [_engine attachNode:source];
    [_engine connect:source to:_engine.mainMixerNode format:format];
    [self playSound];
}

- (void)playSound {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (self->_engine && !self->_engine.running && UIApplication.sharedApplication.applicationState != UIApplicationStateBackground) {
            [AVAudioSession.sharedInstance setActive:YES error:nil];
            NSError *error = nil;
            if (![self->_engine startAndReturnError:&error]) {
                NSLog(@"no sound: %@", error);
            }
        }
    });
}

// Phone calls, Siri and alarms stop the audio session; start it again afterwards.
- (void)interrupted:(NSNotification *)note {
    AVAudioSessionInterruptionType type = [note.userInfo[AVAudioSessionInterruptionTypeKey] unsignedIntegerValue];
    if (type == AVAudioSessionInterruptionTypeBegan) {
        [_engine pause];
        return;
    }
    if (UIApplication.sharedApplication.applicationState == UIApplicationStateBackground) {
        return;
    }
    dispatch_async(dispatch_get_main_queue(), ^{
        [AVAudioSession.sharedInstance setActive:YES error:nil];
    });
    [self playSound];
}

// iOS ends apps that use the graphics card in the background.
- (void)leave {
    if (_game) {
        game_pause(_game);
    }
    _clock.paused = YES;
    [_engine pause];
}

- (void)enter {
    _last = 0;
    _clock.paused = NO;
    [self playSound];
}

- (void)frame:(CADisplayLink *)clock {
    double dt = _last > 0 ? clock.timestamp - _last : 1.0 / 60;
    _last = clock.timestamp;
    int32_t status = game_tick(_game, dt);
    if (status == 1 && !_ready) {
        _ready = YES;
        _label.hidden = YES;
        // The screen must stay on while the player only holds the phone.
        UIApplication.sharedApplication.idleTimerDisabled = YES;
        // Automatic tests start a mission with this variable.
        const char *start = getenv("AIR_DOMINION_START");
        if (start) {
            game_start(_game, strcmp(start, "runway") == 0);
        }
    } else if (status == 2) {
        _label.hidden = NO;
        _label.text = @(game_failure(_game));
        [_label.superview bringSubviewToFront:_label];
        clock.paused = YES;
        [clock invalidate];
        _clock = nil;
        [_engine stop];
    }
}

- (void)send:(NSSet<UITouch *> *)touches phase:(int32_t)phase {
    if (!_game) {
        return;
    }
    CGFloat scale = self.view.contentScaleFactor;
    for (UITouch *touch in touches) {
        CGPoint at = [touch locationInView:self.view];
        game_touch(_game, (uint64_t)(uintptr_t)touch, phase, at.x * scale, at.y * scale);
    }
}

- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self send:touches phase:0];
}

- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self send:touches phase:1];
}

- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self send:touches phase:2];
}

- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self send:touches phase:2];
}
@end

@interface SceneDelegate : UIResponder <UIWindowSceneDelegate>
@property(nonatomic, strong) UIWindow *window;
@end

@implementation SceneDelegate
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
    self.window.rootViewController = [GameController new];
    [self.window makeKeyAndVisible];
}
@end

@interface AppDelegate : UIResponder <UIApplicationDelegate>
@end

@implementation AppDelegate
@end

int main(int argc, char *argv[]) {
    @autoreleasepool {
        return UIApplicationMain(argc, argv, nil, NSStringFromClass(AppDelegate.class));
    }
}
